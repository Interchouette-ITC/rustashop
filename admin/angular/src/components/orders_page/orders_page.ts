import { Component, effect, inject, signal } from "@angular/core";

import {
  AdminOrdersApi,
  ORDER_STATUSES,
  type MoneyDto,
  type OrderDto,
} from "@rustashop/admin-api";
import { AdminTokenStore, formatApiError } from "@rustashop/admin-core";
import {
  template as ordersPageTpl,
  styles as ordersPageStyles,
} from "@generated/orders_page.ng";

@Component({
  selector: "rs-orders-page",
  template: ordersPageTpl,
  styles: ordersPageStyles,
})
export class OrdersPage {
  private readonly api = inject(AdminOrdersApi);
  private readonly tokens = inject(AdminTokenStore);

  protected readonly statuses = ORDER_STATUSES;
  private readonly orders = signal<OrderDto[]>([]);
  private readonly isBusy = signal(false);
  private readonly errorText = signal<string | null>(null);
  protected readonly hasToken = this.tokens.hasToken;

  protected get hasError(): boolean {
    return !!this.errorText();
  }

  protected get errorMessage(): string {
    return this.errorText() ?? "";
  }

  protected get busy(): boolean {
    return this.isBusy();
  }

  protected get loading(): boolean {
    return this.isBusy() && this.orders().length === 0 && this.hasToken();
  }

  protected get needsToken(): boolean {
    return !this.hasToken();
  }

  protected get empty(): boolean {
    return this.hasToken() && !this.isBusy() && this.orders().length === 0;
  }

  protected get hasOrders(): boolean {
    return this.hasToken() && this.orders().length > 0;
  }

  protected get orderIds(): string[] {
    return this.orders().map((order) => order.id);
  }

  constructor() {
    effect(() => {
      if (this.tokens.hasToken()) {
        void this.reload();
      } else {
        this.orders.set([]);
        this.errorText.set(null);
      }
    });
  }

  protected orderNumber(id: string): string {
    return this.orders().find((order) => order.id === id)?.number ?? "";
  }

  protected orderState(id: string): string {
    return this.orders().find((order) => order.id === id)?.state ?? "";
  }

  protected orderTotal(id: string): string {
    const order = this.orders().find((item) => item.id === id);
    if (!order) {
      return "";
    }
    return this.formatMoney(order.total);
  }

  protected async reload(): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      const page = await this.api.list(token);
      this.orders.set(page.items);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to load orders."));
      this.orders.set([]);
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async setStatus(id: string, ev: Event): Promise<void> {
    const status = (ev.target as HTMLSelectElement | null)?.value ?? "";
    const order = this.orders().find((item) => item.id === id);
    if (!order || !status || status === order.state) {
      return;
    }
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      const updated = await this.api.patchStatus(token, order.id, status);
      this.orders.update((rows) =>
        rows.map((row) => (row.id === updated.id ? updated : row)),
      );
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to update status."));
      await this.reload();
    } finally {
      this.isBusy.set(false);
    }
  }

  private formatMoney(money: MoneyDto): string {
    const major = (money.amount_minor / 100).toFixed(2);
    return `${major} ${money.currency}`;
  }
}
