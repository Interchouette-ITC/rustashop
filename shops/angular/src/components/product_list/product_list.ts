import { Component, OnInit, inject } from '@angular/core';

import { CatalogStore, type CatalogSortOrder } from '@rustashop/shop-core';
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

  protected get searchQuery(): string {
    return this.catalog.searchQuery().trim();
  }

  protected get hasSearch(): boolean {
    return this.searchQuery.length > 0;
  }

  protected get sortOrder(): string {
    return this.catalog.sortOrder();
  }

  protected get empty(): boolean {
    return !this.loading && !this.hasError && this.catalog.products().length === 0;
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
    void this.catalog.loadProducts().catch(() => {
      // Error signal already set by CatalogStore.
    });
  }

  protected reload(): void {
    void this.catalog.loadProducts().catch(() => {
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

  protected productMonogram(id: string): string {
    return productMonogram(this.productName(id));
  }

  protected productVisualClass(id: string): string {
    return productVisualClass(this.productSlug(id) || this.productName(id));
  }
}
