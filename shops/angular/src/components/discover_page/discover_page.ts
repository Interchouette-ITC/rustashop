import { Component, OnInit, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';

import { CatalogApi, ShopAiApi, type AiToolDto } from '@rustashop/shop-api';
import { formatApiError } from '@rustashop/shop-core';
import {
  template as discoverPageTpl,
  styles as discoverPageStyles,
} from '@generated/discover_page.ng';

export interface ProductHit {
  id: string;
  name: string;
}

@Component({
  selector: 'rs-discover-page',
  template: discoverPageTpl,
  styles: discoverPageStyles,
})
export class DiscoverPage implements OnInit {
  private readonly ai = inject(ShopAiApi);
  private readonly catalog = inject(CatalogApi);

  private readonly toolsSig = signal<AiToolDto[]>([]);
  private readonly hitsSig = signal<ProductHit[]>([]);
  private readonly busySig = signal(false);
  private readonly errorText = signal('');

  protected get busy(): boolean {
    return this.busySig();
  }

  protected get hasError(): boolean {
    return !!this.errorText();
  }

  protected get errorMessage(): string {
    return this.errorText();
  }

  protected get hasHits(): boolean {
    return this.hitsSig().length > 0;
  }

  protected get hitIds(): string[] {
    return this.hitsSig().map((hit) => hit.id);
  }

  protected get emptyTools(): boolean {
    return this.toolsSig().length === 0;
  }

  protected get toolNames(): string[] {
    return this.toolsSig().map((tool) => tool.name);
  }

  ngOnInit(): void {
    void this.reloadTools();
  }

  protected hitHref(id: string): string {
    return `/products/${id}`;
  }

  protected hitName(id: string): string {
    return this.hitsSig().find((hit) => hit.id === id)?.name ?? '';
  }

  protected toolSummary(name: string): string {
    return this.toolsSig().find((tool) => tool.name === name)?.summary ?? '';
  }

  protected toolEffect(name: string): string {
    return this.toolsSig().find((tool) => tool.name === name)?.effect ?? '';
  }

  protected toolApprove(name: string): string {
    const tool = this.toolsSig().find((item) => item.name === name);
    if (!tool) {
      return '';
    }
    return tool.human_approve_for_autonomous ? 'yes' : 'no';
  }

  protected toolOpenapi(name: string): string {
    const tool = this.toolsSig().find((item) => item.name === name);
    if (!tool) {
      return '';
    }
    return `${tool.method} ${tool.openapi_path}`;
  }

  protected async reloadTools(): Promise<void> {
    this.busySig.set(true);
    this.errorText.set('');
    try {
      this.toolsSig.set(await this.ai.listTools());
    } catch (err: unknown) {
      this.errorText.set(formatApiError(err, 'Failed to load AI tools.'));
      this.toolsSig.set([]);
    } finally {
      this.busySig.set(false);
    }
  }

  protected async runListProducts(): Promise<void> {
    this.busySig.set(true);
    this.errorText.set('');
    try {
      const page = await firstValueFrom(this.catalog.listProducts());
      this.hitsSig.set(
        (page.items ?? []).map((product) => ({
          id: product.id,
          name: product.name,
        })),
      );
    } catch (err: unknown) {
      this.errorText.set(formatApiError(err, 'Failed to list products.'));
      this.hitsSig.set([]);
    } finally {
      this.busySig.set(false);
    }
  }
}
