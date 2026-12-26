import { Injectable, computed, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';

import { CatalogApi, type ProductDetailResponse, type ProductResponse } from '../../api';
import { formatApiError } from '../http/api-error';

export type CatalogSortOrder = 'featured' | 'name-asc' | 'name-desc';

/**
 * Catalog session state (list + last detail + client-side search/sort).
 * Pages bind signals; HTTP stays in `CatalogApi`.
 */
@Injectable({ providedIn: 'root' })
export class CatalogStore {
  private readonly catalogApi = inject(CatalogApi);

  private readonly productsSignal = signal<ProductResponse[]>([]);
  private readonly productSignal = signal<ProductDetailResponse | null>(null);
  private readonly loadingListSignal = signal(false);
  private readonly loadingDetailSignal = signal(false);
  private readonly errorSignal = signal<string | null>(null);
  private readonly searchQuerySignal = signal('');
  private readonly sortOrderSignal = signal<CatalogSortOrder>('featured');

  readonly products = this.productsSignal.asReadonly();
  readonly product = this.productSignal.asReadonly();
  readonly loadingList = this.loadingListSignal.asReadonly();
  readonly loadingDetail = this.loadingDetailSignal.asReadonly();
  readonly error = this.errorSignal.asReadonly();
  readonly searchQuery = this.searchQuerySignal.asReadonly();
  readonly sortOrder = this.sortOrderSignal.asReadonly();
  readonly hasProducts = computed(() => this.productsSignal().length > 0);

  readonly filteredProducts = computed(() => {
    const query = this.searchQuerySignal().trim().toLowerCase();
    const order = this.sortOrderSignal();
    let list = this.productsSignal();

    if (query) {
      list = list.filter((product) => {
        const hay = `${product.name} ${product.slug} ${product.description ?? ''}`.toLowerCase();
        return hay.includes(query);
      });
    }

    if (order === 'name-asc') {
      return [...list].sort((a, b) => a.name.localeCompare(b.name));
    }
    if (order === 'name-desc') {
      return [...list].sort((a, b) => b.name.localeCompare(a.name));
    }
    return list;
  });

  setSearchQuery(query: string): void {
    this.searchQuerySignal.set(query);
  }

  setSortOrder(order: CatalogSortOrder): void {
    this.sortOrderSignal.set(order);
  }

  /** Loads the product list into `products`. */
  async loadProducts(): Promise<void> {
    this.loadingListSignal.set(true);
    this.errorSignal.set(null);
    try {
      const body = await firstValueFrom(this.catalogApi.listProducts());
      this.productsSignal.set(body.items);
    } catch (err) {
      this.productsSignal.set([]);
      this.errorSignal.set(formatApiError(err, 'Could not load catalog.'));
      throw err;
    } finally {
      this.loadingListSignal.set(false);
    }
  }

  /** Loads one product detail (with variants) into `product`. */
  async loadProduct(id: string): Promise<ProductDetailResponse> {
    this.loadingDetailSignal.set(true);
    this.errorSignal.set(null);
    try {
      const body = await firstValueFrom(this.catalogApi.getProduct(id));
      this.productSignal.set(body);
      return body;
    } catch (err) {
      this.productSignal.set(null);
      this.errorSignal.set(formatApiError(err, 'Could not load product.'));
      throw err;
    } finally {
      this.loadingDetailSignal.set(false);
    }
  }

  clearError(): void {
    this.errorSignal.set(null);
  }
}
