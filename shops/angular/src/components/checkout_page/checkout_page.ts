import { Component, inject } from '@angular/core';
import { Router } from '@angular/router';

import type { OrderResponse } from '@rustashop/shop-api';
import { MoneyPipe } from '@rustashop/shop-shared';
import {
  template as checkoutPageTpl,
  styles as checkoutPageStyles,
} from '@generated/checkout_page.ng';

@Component({
  selector: 'rs-checkout-page',
  template: checkoutPageTpl,
  styles: checkoutPageStyles,
})
export class CheckoutPage {
  private readonly router = inject(Router);
  private readonly money = new MoneyPipe();

  protected readonly missing: boolean;
  protected readonly orderId: string;
  protected readonly orderNumber: string;
  protected readonly orderState: string;
  protected readonly paymentStatus: string;
  protected readonly orderTotal: string;
  protected readonly lineSummary: string;
  protected readonly cartHref = '/cart';
  protected readonly catalogHref = '/';

  constructor() {
    const order = readOrder(this.router);
    this.missing = order == null;
    this.orderId = order?.id ?? '';
    this.orderNumber = order?.number ?? '';
    this.orderState = order?.state ?? '';
    this.paymentStatus = order?.payment_status ?? '';
    this.orderTotal = order
      ? this.money.transform(order.total.amount_minor, order.total.currency)
      : '';
    this.lineSummary = order ? lineSummary(order, this.money) : '';
  }
}

function lineSummary(order: OrderResponse, money: MoneyPipe): string {
  const lineCount = order.lines?.length ?? 0;
  const first = order.lines?.[0];
  if (!first) {
    return `Lines: 0 · Items total: ${money.transform(order.items_total.amount_minor, order.items_total.currency)} · Currency: ${order.currency}`;
  }
  return `Lines: ${lineCount} · Items total: ${money.transform(order.items_total.amount_minor, order.items_total.currency)} · First ${first.id}: ${first.product_name} (${first.variant_sku}) · qty ${first.quantity} · unit ${money.transform(first.unit_price.amount_minor, first.unit_price.currency)} · line ${money.transform(first.line_total.amount_minor, first.line_total.currency)}`;
}

function readOrder(router: Router): OrderResponse | null {
  const fromNav = router.getCurrentNavigation()?.extras.state?.['order'] as
    OrderResponse | undefined;
  if (fromNav) {
    return fromNav;
  }
  const fromHistory = history.state?.['order'] as OrderResponse | undefined;
  return fromHistory ?? null;
}
