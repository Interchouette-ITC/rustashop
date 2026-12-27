import { Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';

import { ApiClient } from './api-client';

/** Product image metadata returned by the media routes. */
export interface ProductMediaDto {
  id: string;
  product_id: string;
  url: string;
  mime_type: string;
  byte_size: number;
  alt_text?: string | null;
  position: number;
  is_cover: boolean;
}

/** List payload for product media routes. */
export interface ProductMediaListDto {
  items: ProductMediaDto[];
}

/** Admin product image client (upload, alt text, cover, reorder, delete). */
@Injectable({ providedIn: 'root' })
export class AdminMediaApi {
  private readonly api = inject(ApiClient);

  private mediaUrl(productId: string): string {
    return this.api.adminUrl(`products/${encodeURIComponent(productId)}/media`);
  }

  private auth(token: string): { headers: { Authorization: string } } {
    return { headers: { Authorization: `Bearer ${token}` } };
  }

  /** Resolves an API-relative media path (`/v1/media/{id}`) for `<img src>`. */
  imageSrc(url: string): string {
    return this.api.url(url);
  }

  list(token: string, productId: string): Promise<ProductMediaListDto> {
    return firstValueFrom(
      this.api.http.get<ProductMediaListDto>(this.mediaUrl(productId), this.auth(token)),
    );
  }

  upload(token: string, productId: string, file: File, altText: string): Promise<ProductMediaDto> {
    const form = new FormData();
    form.append('file', file, file.name);
    if (altText.trim()) {
      form.append('alt_text', altText.trim());
    }
    return firstValueFrom(
      this.api.http.post<ProductMediaDto>(this.mediaUrl(productId), form, this.auth(token)),
    );
  }

  patch(
    token: string,
    productId: string,
    mediaId: string,
    body: { alt_text?: string | null; is_cover?: boolean },
  ): Promise<ProductMediaDto> {
    return firstValueFrom(
      this.api.http.patch<ProductMediaDto>(
        `${this.mediaUrl(productId)}/${encodeURIComponent(mediaId)}`,
        body,
        this.auth(token),
      ),
    );
  }

  reorder(token: string, productId: string, ids: string[]): Promise<ProductMediaListDto> {
    return firstValueFrom(
      this.api.http.patch<ProductMediaListDto>(this.mediaUrl(productId), { ids }, this.auth(token)),
    );
  }

  delete(token: string, productId: string, mediaId: string): Promise<void> {
    return firstValueFrom(
      this.api.http.delete<void>(
        `${this.mediaUrl(productId)}/${encodeURIComponent(mediaId)}`,
        this.auth(token),
      ),
    );
  }
}
