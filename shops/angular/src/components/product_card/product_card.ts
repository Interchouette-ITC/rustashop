import { Component, Input } from '@angular/core';

import { productMonogram } from '@rustashop/shop-shared';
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

  protected get monogram(): string {
    return productMonogram(this.name ?? '');
  }
}
