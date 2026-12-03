import { Component, effect, inject, signal } from "@angular/core";

import { AdminProductsApi, type ProductDto } from "@rustashop/admin-api";
import { AdminTokenStore, formatApiError } from "@rustashop/admin-core";
import {
  template as productsPageTpl,
  styles as productsPageStyles,
} from "@generated/products_page.ng";

@Component({
  selector: "rs-products-page",
  template: productsPageTpl,
  styles: productsPageStyles,
})
export class ProductsPage {
  private readonly api = inject(AdminProductsApi);
  private readonly tokens = inject(AdminTokenStore);

  private readonly products = signal<ProductDto[]>([]);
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
    return this.isBusy() && this.products().length === 0 && this.hasToken();
  }

  protected get needsToken(): boolean {
    return !this.hasToken();
  }

  protected get empty(): boolean {
    return this.hasToken() && !this.isBusy() && this.products().length === 0;
  }

  protected get hasProducts(): boolean {
    return this.hasToken() && this.products().length > 0;
  }

  protected get productIds(): string[] {
    return this.products().map((product) => product.id);
  }

  constructor() {
    effect(() => {
      if (this.tokens.hasToken()) {
        void this.reload();
      } else {
        this.products.set([]);
        this.errorText.set(null);
      }
    });
  }

  protected productName(id: string): string {
    return this.products().find((product) => product.id === id)?.name ?? "";
  }

  protected productSlug(id: string): string {
    return this.products().find((product) => product.id === id)?.slug ?? "";
  }

  protected productEnabled(id: string): string {
    const product = this.products().find((item) => item.id === id);
    if (!product) {
      return "";
    }
    return product.enabled ? "yes" : "no";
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
      this.products.set(page.items);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to load products."));
      this.products.set([]);
    } finally {
      this.isBusy.set(false);
    }
  }
}
