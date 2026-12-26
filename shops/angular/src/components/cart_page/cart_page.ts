import { Component, OnInit, inject, signal } from '@angular/core';
import { Router } from '@angular/router';

import { CartStore, CheckoutService, formatApiError } from '@rustashop/shop-core';
import { MoneyPipe, productMonogram, productVisualClass } from '@rustashop/shop-shared';
import { template as cartPageTpl, styles as cartPageStyles } from '@generated/cart_page.ng';

@Component({
  selector: 'rs-cart-page',
  template: cartPageTpl,
  styles: cartPageStyles,
})
export class CartPage implements OnInit {
  private readonly cartStore = inject(CartStore);
  private readonly checkout = inject(CheckoutService);
  private readonly router = inject(Router);
  private readonly money = new MoneyPipe();
  private readonly errorText = signal('');

  protected readonly catalogHref = '/';

  protected get busy(): boolean {
    return this.cartStore.busy();
  }

  protected get checkingOut(): boolean {
    return this.checkout.busy();
  }

  protected get hasError(): boolean {
    return !!this.errorText();
  }

  protected get errorMessage(): string {
    return this.errorText();
  }

  protected get loading(): boolean {
    return this.busy && !this.cartStore.cart();
  }

  protected get empty(): boolean {
    const cart = this.cartStore.cart();
    return !this.busy && (!cart || (cart.lines?.length ?? 0) === 0);
  }

  protected get hasLines(): boolean {
    return (this.cartStore.cart()?.lines?.length ?? 0) > 0;
  }

  protected get checkoutDisabled(): boolean {
    return this.busy || this.checkingOut;
  }

  protected get lineIds(): string[] {
    return this.cartStore.cart()?.lines?.map((line) => line.id) ?? [];
  }

  protected get cartTotal(): string {
    const cart = this.cartStore.cart();
    if (!cart) {
      return '';
    }
    return this.money.transform(cart.items_total.amount_minor, cart.items_total.currency);
  }

  ngOnInit(): void {
    void this.cartStore.ensureCart().catch((err: unknown) => {
      this.errorText.set(formatApiError(err, 'Cart action failed.'));
    });
  }

  protected lineName(id: string): string {
    return this.cartStore.cart()?.lines?.find((line) => line.id === id)?.product_name ?? '';
  }

  protected lineSku(id: string): string {
    return this.cartStore.cart()?.lines?.find((line) => line.id === id)?.variant_sku ?? '';
  }

  protected lineQty(id: string): string {
    return String(this.cartStore.cart()?.lines?.find((line) => line.id === id)?.quantity ?? 1);
  }

  protected lineUnit(id: string): string {
    const line = this.cartStore.cart()?.lines?.find((item) => item.id === id);
    if (!line) {
      return '';
    }
    return this.money.transform(line.unit_price.amount_minor, line.unit_price.currency);
  }

  protected lineTotal(id: string): string {
    const line = this.cartStore.cart()?.lines?.find((item) => item.id === id);
    if (!line) {
      return '';
    }
    return this.money.transform(line.line_total.amount_minor, line.line_total.currency);
  }

  protected lineMonogram(id: string): string {
    return productMonogram(this.lineName(id));
  }

  protected lineVisualClass(id: string): string {
    return productVisualClass(this.lineName(id));
  }

  protected async decrementLine(lineId: string): Promise<void> {
    const current = Number.parseInt(this.lineQty(lineId), 10) || 1;
    if (current <= 1) {
      return;
    }
    await this.updateLineQuantity(lineId, current - 1);
  }

  protected async incrementLine(lineId: string): Promise<void> {
    const current = Number.parseInt(this.lineQty(lineId), 10) || 1;
    await this.updateLineQuantity(lineId, current + 1);
  }

  protected async setQuantity(lineId: string, ev: Event): Promise<void> {
    const raw = (ev.target as HTMLInputElement | null)?.value ?? '1';
    const qty = Math.max(1, Math.floor(Number.parseInt(raw, 10) || 1));
    await this.updateLineQuantity(lineId, qty);
  }

  protected async remove(lineId: string): Promise<void> {
    this.errorText.set('');
    try {
      await this.cartStore.removeLine(lineId);
    } catch (err) {
      this.errorText.set(formatApiError(err, 'Cart action failed.'));
    }
  }

  protected async placeOrder(): Promise<void> {
    this.errorText.set('');
    try {
      const order = await this.checkout.placeOrder();
      await this.router.navigate(['/checkout', order.id], {
        state: { order },
      });
    } catch (err) {
      this.errorText.set(this.checkout.error() ?? formatApiError(err, 'Checkout failed.'));
    }
  }

  private async updateLineQuantity(lineId: string, qty: number): Promise<void> {
    this.errorText.set('');
    try {
      await this.cartStore.updateLine(lineId, qty);
    } catch (err) {
      this.errorText.set(formatApiError(err, 'Cart action failed.'));
    }
  }
}
