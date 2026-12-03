import { Component, OnInit, inject } from '@angular/core';

import { CatalogStore } from '@rustashop/shop-core';
import { template as productListTpl, styles as productListStyles } from '@generated/product_list.ng';

@Component({
  selector: 'rs-product-list',
  template: productListTpl,
  styles: productListStyles,
})
export class ProductListPage implements OnInit {
  private readonly catalog = inject(CatalogStore);

  protected get loading(): boolean {
    return this.catalog.loadingList();
  }

  protected get hasError(): boolean {
    return !!this.catalog.error();
  }

  protected get errorMessage(): string {
    return this.catalog.error() ?? '';
  }

  protected get empty(): boolean {
    return !this.loading && !this.hasError && this.catalog.products().length === 0;
  }

  protected get hasProducts(): boolean {
    return this.catalog.products().length > 0;
  }

  protected get productIds(): string[] {
    return this.catalog.products().map((product) => product.id);
  }

  ngOnInit(): void {
    void this.catalog.loadProducts().catch(() => {
      // Error signal already set by CatalogStore.
    });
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
}
