import { Injectable, inject } from '@angular/core';
import { Observable } from 'rxjs';

import { ApiClient } from './api-client';
import type {
  CategoryTreeResponse,
  ProductDetailResponse,
  ProductListResponse,
} from './models';

/** Catalog product and category routes. */
@Injectable({ providedIn: 'root' })
export class CatalogApi {
  private readonly client = inject(ApiClient);

  listCategories(): Observable<CategoryTreeResponse> {
    return this.client.http.get<CategoryTreeResponse>(this.client.url('/v1/categories'));
  }

  listProducts(): Observable<ProductListResponse> {
    return this.client.http.get<ProductListResponse>(this.client.url('/v1/products'));
  }

  listCategoryProducts(slug: string): Observable<ProductListResponse> {
    return this.client.http.get<ProductListResponse>(
      this.client.url(`/v1/categories/${encodeURIComponent(slug)}/products`),
    );
  }

  getProduct(id: string): Observable<ProductDetailResponse> {
    return this.client.http.get<ProductDetailResponse>(this.client.url(`/v1/products/${id}`));
  }
}
