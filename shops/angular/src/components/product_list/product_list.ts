import { Component, OnDestroy, OnInit, inject } from '@angular/core';
import { ActivatedRoute } from '@angular/router';
import { Subscription } from 'rxjs';

import { CatalogStore, type CatalogSortOrder } from '@rustashop/shop-core';
import { mediaUrl } from '../../app/api/media-url';
import { productMonogram, productVisualClass } from '@rustashop/shop-shared';
import {
  template as productListTpl,
  styles as productListStyles,
} from '@generated/product_list.ng';

@Component({
  selector: 'rs-product-list',
  template: productListTpl,
  styles: productListStyles,
})
export class ProductListPage implements OnInit, OnDestroy {
  private readonly catalog = inject(CatalogStore);
  private readonly route = inject(ActivatedRoute);
  private routeSub?: Subscription;

  protected get loading(): boolean {
    return this.catalog.loadingList();
  }

  protected get hasError(): boolean {
    return !!this.catalog.error();
  }

  protected get errorMessage(): string {
    return this.catalog.error() ?? '';
  }

  protected get searchQuery(): string {
    return this.catalog.searchQuery().trim();
  }

  protected get hasSearch(): boolean {
    return this.searchQuery.length > 0;
  }

  protected get sortOrder(): string {
    return this.catalog.sortOrder();
  }

  protected get hasCategories(): boolean {
    return this.catalog.flatCategories().length > 0;
  }

  protected get categorySlugs(): string[] {
    return this.catalog.flatCategories().map((cat) => cat.slug);
  }

  protected get hasActiveCategory(): boolean {
    return !!this.catalog.activeCategorySlug();
  }

  protected get activeCategoryLabel(): string {
    const slug = this.catalog.activeCategorySlug();
    if (!slug) {
      return 'All products';
    }
    return this.catalog.flatCategories().find((cat) => cat.slug === slug)?.name ?? slug;
  }

  protected get catalogHeading(): string {
    return this.hasActiveCategory ? this.activeCategoryLabel : 'Catalog';
  }

  protected get allCategoriesClass(): string {
    return this.hasActiveCategory
      ? 'catalog__category-pill'
      : 'catalog__category-pill catalog__category-pill--active';
  }

  protected get empty(): boolean {
    return (
      !this.loading &&
      !this.hasError &&
      !this.hasActiveCategory &&
      this.catalog.products().length === 0
    );
  }

  protected get emptyCategory(): boolean {
    return (
      !this.loading &&
      !this.hasError &&
      this.hasActiveCategory &&
      this.catalog.products().length === 0
    );
  }

  protected get emptySearch(): boolean {
    return (
      !this.loading &&
      !this.hasError &&
      this.catalog.products().length > 0 &&
      this.catalog.filteredProducts().length === 0
    );
  }

  protected get hasProducts(): boolean {
    return this.catalog.filteredProducts().length > 0;
  }

  protected get productIds(): string[] {
    return this.catalog.filteredProducts().map((product) => product.id);
  }

  protected get productCountLabel(): string {
    const count = this.catalog.filteredProducts().length;
    return count === 1 ? '1 product' : `${count} products`;
  }

  ngOnInit(): void {
    void this.catalog.loadCategories();
    this.routeSub = this.route.paramMap.subscribe((params) => {
      const slug = params.get('slug');
      void this.catalog.loadProducts(slug).catch(() => {
        // Error signal already set by CatalogStore.
      });
    });
  }

  ngOnDestroy(): void {
    this.routeSub?.unsubscribe();
  }

  protected reload(): void {
    void this.catalog.loadCategories();
    void this.catalog.loadProducts(this.catalog.activeCategorySlug()).catch(() => {
      // Error signal already set by CatalogStore.
    });
  }

  protected clearSearch(): void {
    this.catalog.setSearchQuery('');
  }

  protected setSort(ev: Event): void {
    const value = (ev.target as HTMLSelectElement | null)?.value as CatalogSortOrder | undefined;
    if (value === 'featured' || value === 'name-asc' || value === 'name-desc') {
      this.catalog.setSortOrder(value);
    }
  }

  protected categoryHref(slug: string): string {
    return `/categories/${encodeURIComponent(slug)}`;
  }

  protected categoryLabel(slug: string): string {
    return this.catalog.flatCategories().find((cat) => cat.slug === slug)?.label ?? slug;
  }

  protected categoryLinkClass(slug: string): string {
    return this.catalog.activeCategorySlug() === slug
      ? 'catalog__category-pill catalog__category-pill--active'
      : 'catalog__category-pill';
  }

  protected detailHref(id: string): string {
    return `/products/${id}`;
  }

  protected productName(id: string): string {
    return this.catalog.products().find((product) => product.id === id)?.name ?? '';
  }

  protected productSlug(id: string): string {
    return this.catalog.products().find((product) => product.id === id)?.slug ?? '';
  }

  protected productDescription(id: string): string {
    return this.catalog.products().find((product) => product.id === id)?.description ?? '';
  }

  private coverImage(id: string) {
    const images = this.catalog.products().find((product) => product.id === id)?.images ?? [];
    return images.find((image) => image.is_cover) ?? images[0];
  }

  protected productImageSrc(id: string): string {
    const cover = this.coverImage(id);
    return cover ? mediaUrl(cover.url) : '';
  }

  protected productImageAlt(id: string): string {
    return this.coverImage(id)?.alt_text || this.productName(id);
  }

  protected productMonogram(id: string): string {
    return productMonogram(this.productName(id));
  }

  protected productVisualClass(id: string): string {
    return productVisualClass(this.productSlug(id) || this.productName(id));
  }
}
