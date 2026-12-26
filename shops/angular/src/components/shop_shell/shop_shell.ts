import { Component, OnInit, inject, signal } from '@angular/core';
import { Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';

import type { CartLineResponse } from '@rustashop/shop-api';
import {
  CartStore,
  CatalogStore,
  CheckoutService,
  ThemeService,
  formatApiError,
} from '@rustashop/shop-core';
import { MoneyPipe, productMonogram, productVisualClass } from '@rustashop/shop-shared';
import { template as shopShellTpl, styles as shopShellStyles } from '@generated/shop_shell.ng';

import { rsConsoleWrite } from '../../app/core/logging/rs-console';

@Component({
  selector: 'rs-shop-shell',
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  template: shopShellTpl,
  styles: shopShellStyles,
})
export class ShopShell implements OnInit {
  private readonly cartStore = inject(CartStore);
  private readonly catalogStore = inject(CatalogStore);
  private readonly checkout = inject(CheckoutService);
  private readonly theme = inject(ThemeService);
  private readonly router = inject(Router);
  private readonly money = new MoneyPipe();

  protected readonly lineCount = this.cartStore.lineCount;
  protected readonly drawerOpen = this.cartStore.drawerOpen;
  protected readonly drawerBusy = this.cartStore.busy;
  protected readonly drawerCheckingOut = this.checkout.busy;
  protected readonly searchQuery = this.catalogStore.searchQuery;
  protected readonly isDark = this.theme.isDark;
  protected readonly brand = signal('rustashop');
  protected readonly brandPrefix = signal('rusta');
  protected readonly brandSuffix = signal('shop');
  protected readonly drawerError = signal('');

  protected drawerLoading(): boolean {
    return this.cartStore.busy() && !this.cartStore.cart();
  }

  protected drawerLines(): CartLineResponse[] {
    return this.cartStore.cart()?.lines ?? [];
  }

  protected drawerEmpty(): boolean {
    return !this.drawerLoading() && this.drawerLines().length === 0;
  }

  protected drawerTotal(): string {
    const cart = this.cartStore.cart();
    if (!cart) {
      return '';
    }
    return this.money.transform(cart.items_total.amount_minor, cart.items_total.currency);
  }

  protected themeToggleLabel(): string {
    return this.isDark() ? 'Switch to light theme' : 'Switch to dark theme';
  }

  protected cartButtonLabel(): string {
    const count = this.lineCount();
    return count === 1 ? 'Open cart (1 item)' : `Open cart (${count} items)`;
  }

  ngOnInit(): void {
    rsConsoleWrite({ ns: 'rs:boot', topic: 'shell' });
    void this.cartStore.ensureCart().catch((err: unknown) => {
      rsConsoleWrite({
        ns: 'rs:cart',
        topic: 'ensureCart',
        level: 'warn',
        kv: { err: err instanceof Error ? err.message : String(err) },
      });
    });
  }

  protected toggleTheme(): void {
    this.theme.toggle();
  }

  protected onSearchInput(ev: Event): void {
    const value = (ev.target as HTMLInputElement | null)?.value ?? '';
    this.catalogStore.setSearchQuery(value);
  }

  protected submitSearch(ev: Event): void {
    ev.preventDefault();
    if (this.router.url !== '/') {
      void this.router.navigate(['/']);
    }
  }

  protected clearSearch(): void {
    this.catalogStore.setSearchQuery('');
  }

  protected openCartDrawer(): void {
    this.drawerError.set('');
    this.cartStore.openDrawer();
  }

  protected closeCartDrawer(): void {
    this.cartStore.closeDrawer();
  }

  protected preventSlot(ev: Event): void {
    ev.preventDefault();
  }

  protected lineMonogram(name: string): string {
    return productMonogram(name);
  }

  protected lineVisualClass(name: string): string {
    return productVisualClass(name);
  }

  protected formatMoney(amountMinor: number, currency: string): string {
    return this.money.transform(amountMinor, currency);
  }

  protected async changeDrawerQty(lineId: string, nextQty: number): Promise<void> {
    if (nextQty < 1) {
      return;
    }
    this.drawerError.set('');
    try {
      await this.cartStore.updateLine(lineId, nextQty);
    } catch (err) {
      this.drawerError.set(formatApiError(err, 'Could not update item quantity.'));
    }
  }

  protected onDrawerQtyInput(lineId: string, ev: Event): void {
    const raw = (ev.target as HTMLInputElement | null)?.value ?? '1';
    const qty = Math.max(1, Math.floor(Number.parseInt(raw, 10) || 1));
    void this.changeDrawerQty(lineId, qty);
  }

  protected async removeDrawerLine(lineId: string): Promise<void> {
    this.drawerError.set('');
    try {
      await this.cartStore.removeLine(lineId);
    } catch (err) {
      this.drawerError.set(formatApiError(err, 'Could not remove item.'));
    }
  }

  protected async drawerCheckout(): Promise<void> {
    this.drawerError.set('');
    try {
      const order = await this.checkout.placeOrder();
      this.cartStore.closeDrawer();
      await this.router.navigate(['/checkout', order.id], { state: { order } });
    } catch (err) {
      this.drawerError.set(this.checkout.error() ?? formatApiError(err, 'Checkout failed.'));
    }
  }
}
