import { Component, Input } from '@angular/core';

import { productMonogram } from '@rustashop/shop-shared';
import type { ProductResponse } from '../../app/api/models';
import { mediaUrl } from '../../app/api/media-url';
import {
  template as productCardTpl,
  styles as productCardStyles,
} from '@generated/product_card.ng';

/** Compact catalog tile. Markup: `@rustashop/template-shop-default`. */
@Component({
  selector: 'rs-product-card',
  template: productCardTpl,
  styles: productCardStyles,
})
export class ProductCard {
  @Input({ required: true }) name!: string;
  @Input({ required: true }) slug!: string;
  @Input() description: string | null | undefined = null;
  @Input({ required: true }) detailHref!: string;
  @Input() images: ProductResponse['images'] = [];

  protected get imageSrc(): string {
    const cover = this.images?.find((image) => image.is_cover) ?? this.images?.[0];
    return cover ? mediaUrl(cover.url) : '';
  }

  protected get imageAlt(): string {
    const cover = this.images?.find((image) => image.is_cover) ?? this.images?.[0];
    return cover?.alt_text || this.name;
  }

  protected get monogram(): string {
    return productMonogram(this.name ?? '');
  }
}
