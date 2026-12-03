//! Build-time SSG: write shop HTML into Trunk `dist/`.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serenade_view::{STATIC_OUTPUT_DIR_ENV, StaticDocumentWriter, TrunkAssetManifest};
use shop_serenade_html::{
    Product, ProductDetail, ProductListResponse, RouteMeta, Site, cart_view, catalog_view,
    discover_view, initialize, product_view, render_route,
};

async fn fetch_products(api_base: &str) -> anyhow::Result<Vec<Product>> {
    let url = format!("{}/v1/products", api_base.trim_end_matches('/'));
    let response = reqwest::get(&url)
        .await
        .with_context(|| format!("GET {url}"))?;
    if !response.status().is_success() {
        bail!("GET {url} returned {}", response.status());
    }
    let body: ProductListResponse = response.json().await.context("decode product list")?;
    Ok(body
        .items
        .into_iter()
        .filter(|product| product.enabled)
        .collect())
}

async fn fetch_product(api_base: &str, id: &str) -> anyhow::Result<ProductDetail> {
    let url = format!("{}/v1/products/{id}", api_base.trim_end_matches('/'));
    let response = reqwest::get(&url)
        .await
        .with_context(|| format!("GET {url}"))?;
    if !response.status().is_success() {
        bail!("GET {url} returned {}", response.status());
    }
    Ok(response.json().await.context("decode product detail")?)
}

async fn prerender(
    output: &Path,
    manifest: &TrunkAssetManifest,
    api_base: &str,
) -> anyhow::Result<()> {
    manifest.validate_output(output).with_context(|| {
        format!(
            "Trunk output {} does not match its manifest",
            output.display()
        )
    })?;
    let site = Site::from_manifest(manifest)?;
    initialize()?;
    let writer = StaticDocumentWriter::new(output);

    let products = match fetch_products(api_base).await {
        Ok(items) => items,
        Err(err) => {
            eprintln!("warning: catalog fetch failed ({err}); prerendering empty catalog");
            Vec::new()
        }
    };

    writer.write(
        "/",
        render_route(
            &RouteMeta {
                path: "/".to_owned(),
                title: "Catalog · rustashop".to_owned(),
                description: "Browse seeded demo products from the Commerce API.".to_owned(),
            },
            &site,
            catalog_view(products.clone()),
        )?,
    )?;

    writer.write(
        "/discover",
        render_route(
            &RouteMeta {
                path: "/discover".to_owned(),
                title: "Discover · rustashop".to_owned(),
                description: "Shop AI surface on the same commerce tools as MCP.".to_owned(),
            },
            &site,
            discover_view(),
        )?,
    )?;

    writer.write(
        "/cart",
        render_route(
            &RouteMeta {
                path: "/cart".to_owned(),
                title: "Cart · rustashop".to_owned(),
                description: "Review cart lines and quantities against the Commerce API.".to_owned(),
            },
            &site,
            cart_view(),
        )?,
    )?;

    for product in &products {
        match fetch_product(api_base, &product.id).await {
            Ok(detail) => {
                let desc = detail
                    .description
                    .clone()
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "Product detail from the Commerce API.".to_owned());
                let path = format!("/products/{}", detail.id);
                writer.write(
                    &path,
                    render_route(
                        &RouteMeta {
                            path: path.clone(),
                            title: format!("{} · rustashop", detail.name),
                            description: desc,
                        },
                        &site,
                        product_view(detail),
                    )?,
                )?;
            }
            Err(err) => eprintln!("warning: skip product {} ({err})", product.id),
        }
    }

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let output = std::env::var_os(STATIC_OUTPUT_DIR_ENV)
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .with_context(|| format!("{STATIC_OUTPUT_DIR_ENV} is not set; run via make shop-ssg"))?;
    let api_base =
        std::env::var("RUSTASHOP_API_BASE").unwrap_or_else(|_| "http://127.0.0.1:8080".to_owned());
    let manifest = TrunkAssetManifest::read_from_env()?;
    prerender(&output, &manifest, &api_base).await?;
    println!(
        "SSG prerendered shop routes into {} (API {api_base})",
        output.display()
    );
    Ok(())
}
