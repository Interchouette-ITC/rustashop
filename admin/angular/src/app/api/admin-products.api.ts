import { Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';

import { ApiClient } from './api-client';
import type {
  CategoryDto,
  CategoryListDto,
  CreateCategoryRequestDto,
  CreateProductRequestDto,
  PatchCategoryRequestDto,
  CreateVariantRequestDto,
  PatchProductRequestDto,
  ProductDetailDto,
  ProductListDto,
  ProductVariantDto,
} from './models';

/** Admin catalog CRUD client (categories, products, variants). */
@Injectable({ providedIn: 'root' })
export class AdminProductsApi {
  private readonly api = inject(ApiClient);

  /** Lists categories ordered by slug. */
  listCategories(token: string, limit = 100): Promise<CategoryListDto> {
    return firstValueFrom(
      this.api.http.get<CategoryListDto>(this.api.adminUrl('categories'), {
        headers: { Authorization: `Bearer ${token}` },
        params: { limit: String(limit) },
      }),
    );
  }

  /** Creates a category. */
  createCategory(token: string, body: CreateCategoryRequestDto): Promise<CategoryDto> {
    return firstValueFrom(
      this.api.http.post<CategoryDto>(this.api.adminUrl('categories'), body, {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Updates or moves a category. */
  patchCategory(
    token: string,
    categoryId: string,
    body: PatchCategoryRequestDto,
  ): Promise<CategoryDto> {
    return firstValueFrom(
      this.api.http.patch<CategoryDto>(this.api.adminUrl(`categories/${categoryId}`), body, {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Deletes a category (promotes children, uncategorizes products). */
  deleteCategory(token: string, categoryId: string): Promise<void> {
    return firstValueFrom(
      this.api.http.delete<void>(this.api.adminUrl(`categories/${categoryId}`), {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Lists all products (includes disabled). */
  list(token: string, limit = 100): Promise<ProductListDto> {
    return firstValueFrom(
      this.api.http.get<ProductListDto>(this.api.adminUrl('products'), {
        headers: { Authorization: `Bearer ${token}` },
        params: { limit: String(limit) },
      }),
    );
  }

  /** Fetches a single product with all variants. */
  get(token: string, productId: string): Promise<ProductDetailDto> {
    return firstValueFrom(
      this.api.http.get<ProductDetailDto>(this.api.adminUrl(`products/${productId}`), {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Creates a product with at least one variant. */
  create(token: string, body: CreateProductRequestDto): Promise<ProductDetailDto> {
    return firstValueFrom(
      this.api.http.post<ProductDetailDto>(this.api.adminUrl('products'), body, {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Updates product metadata and optional variants. */
  patch(token: string, productId: string, body: PatchProductRequestDto): Promise<ProductDetailDto> {
    return firstValueFrom(
      this.api.http.patch<ProductDetailDto>(this.api.adminUrl(`products/${productId}`), body, {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Deletes a product without breaking historical order line snapshots. */
  delete(token: string, productId: string): Promise<void> {
    return firstValueFrom(
      this.api.http.delete<void>(this.api.adminUrl(`products/${productId}`), {
        headers: { Authorization: `Bearer ${token}` },
      }),
    );
  }

  /** Creates a variant on an existing product. */
  createVariant(
    token: string,
    productId: string,
    body: CreateVariantRequestDto,
  ): Promise<ProductVariantDto> {
    return firstValueFrom(
      this.api.http.post<ProductVariantDto>(
        this.api.adminUrl(`products/${productId}/variants`),
        body,
        { headers: { Authorization: `Bearer ${token}` } },
      ),
    );
  }

  /** Deletes a variant from a product. */
  deleteVariant(token: string, productId: string, variantId: string): Promise<void> {
    return firstValueFrom(
      this.api.http.delete<void>(
        this.api.adminUrl(`products/${productId}/variants/${variantId}`),
        { headers: { Authorization: `Bearer ${token}` } },
      ),
    );
  }
}
