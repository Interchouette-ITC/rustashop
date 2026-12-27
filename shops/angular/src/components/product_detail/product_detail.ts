import { Component, OnInit, inject, signal } from '@angular/core';
import { ActivatedRoute } from '@angular/router';

import { CartStore, CatalogStore, formatApiError } from '@rustashop/shop-core';
import { MoneyPipe, productMonogram, productVisualClass } from '@rustashop/shop-shared';
import { mediaUrl } from '../../app/api/media-url';
import {
  template as productDetailTpl,
  styles as productDetailStyles,
} from '@generated/product_detail.ng';

@Component({
  selector: 'rs-product-detail',
  template: productDetailTpl,
  styles: productDetailStyles,
})
export class ProductDetailPage implements OnInit {
  private readonly catalog = inject(CatalogStore);
  private readonly cartStore = inject(CartStore);
  private readonly route = inject(ActivatedRoute);
  private readonly money = new MoneyPipe();

  private readonly errorText = signal('');
  private readonly noticeText = signal('');
  private readonly selectedId = signal('');
  private readonly qty = signal('1');
  private readonly isAdding = signal(false);

  protected readonly catalogHref = '/';
  protected readonly cartHref = '/cart';

  protected get loading(): boolean {
    return this.catalog.loadingDetail();
  }

  protected get hasError(): boolean {
    return !!this.errorText();
  }

  protected get errorMessage(): string {
    return this.errorText();
  }

  protected get hasProduct(): boolean {
    return !!this.catalog.product();
  }

  protected get productName(): string {
    return this.catalog.product()?.name ?? '';
  }

  protected get productSlug(): string {
    return this.catalog.product()?.slug ?? '';
  }

  protected get productDescription(): string {
    return this.catalog.product()?.description ?? '';
  }

  private readonly selectedImageId = signal('');

  private get images() {
    return this.catalog.product()?.images ?? [];
  }

  private imageById(id: string) {
    return this.images.find((image) => image.id === id);
  }

  private get currentImage() {
    const images = this.images;
    return (
      images.find((image) => image.id === this.selectedImageId()) ??
      images.find((image) => image.is_cover) ??
      images[0]
    );
  }

  protected get hasImages(): boolean {
    return this.images.length > 0;
  }

  protected get hasMultipleImages(): boolean {
    return this.images.length > 1;
  }

  protected get imageIds(): string[] {
    return this.images.map((image) => image.id);
  }

  protected get selectedImageSrc(): string {
    const image = this.currentImage;
    return image ? mediaUrl(image.url) : '';
  }

  protected get selectedImageAlt(): string {
    return this.currentImage?.alt_text || this.productName;
  }

  protected imageSrc(id: string): string {
    const image = this.imageById(id);
    return image ? mediaUrl(image.url) : '';
  }

  protected imageAlt(id: string): string {
    return this.imageById(id)?.alt_text || this.productName;
  }

  protected imageSelected(id: string): boolean {
    return this.currentImage?.id === id;
  }

  protected imageThumbClass(id: string): string {
    return this.imageSelected(id) ? 'detail__thumb detail__thumb--active' : 'detail__thumb';
  }

  protected selectImage(id: string): void {
    this.selectedImageId.set(id);
  }

  protected get productMonogram(): string {
    return productMonogram(this.productName);
  }

  protected get productVisualClass(): string {
    return productVisualClass(this.productSlug || this.productName);
  }

  protected get notice(): string {
    return this.noticeText();
  }

  protected get emptyVariants(): boolean {
    const product = this.catalog.product();
    return !!product && (product.variants?.length ?? 0) === 0;
  }

  protected get hasVariants(): boolean {
    return (this.catalog.product()?.variants?.length ?? 0) > 0;
  }

  protected get variantIds(): string[] {
    return this.catalog.product()?.variants?.map((variant) => variant.id) ?? [];
  }

  protected get selectedVariantId(): string {
    return this.selectedId();
  }

  protected get selectedPrice(): string {
    const variant = this.activeVariant();
    if (!variant) {
      return '';
    }
    return this.money.transform(variant.price.amount_minor, variant.price.currency);
  }

  protected get selectedStockLabel(): string {
    const variant = this.activeVariant();
    if (!variant) {
      return '';
    }
    if (variant.stock_quantity <= 0) {
      return 'Out of stock';
    }
    if (variant.stock_quantity <= 5) {
      return `Low stock · ${variant.stock_quantity} left`;
    }
    return `In stock · ${variant.stock_quantity} available`;
  }

  protected get selectedStockBadgeClass(): string {
    const variant = this.activeVariant();
    if (!variant || variant.stock_quantity <= 0) {
      return 'rs-badge rs-badge--danger';
    }
    if (variant.stock_quantity <= 5) {
      return 'rs-badge rs-badge--warn';
    }
    return 'rs-badge rs-badge--success';
  }

  protected get quantity(): string {
    return this.qty();
  }

  protected get adding(): boolean {
    return this.isAdding();
  }

  protected get addDisabled(): boolean {
    const variant = this.activeVariant();
    return this.isAdding() || !variant || variant.stock_quantity <= 0;
  }

  protected get addLabel(): string {
    const variant = this.activeVariant();
    if (variant && variant.stock_quantity <= 0) {
      return 'Out of stock';
    }
    return this.isAdding() ? 'Adding…' : 'Add to cart';
  }

  ngOnInit(): void {
    const id = this.route.snapshot.paramMap.get('id');
    if (!id) {
      this.errorText.set('Missing product id.');
      return;
    }
    void this.catalog
      .loadProduct(id)
      .then((body) => {
        this.errorText.set('');
        this.selectedId.set(body.variants[0]?.id ?? '');
      })
      .catch((err: unknown) => {
        this.errorText.set(this.catalog.error() ?? formatApiError(err));
      });
  }

  protected variantLabel(id: string): string {
    const variant = this.catalog.product()?.variants?.find((item) => item.id === id);
    if (!variant) {
      return '';
    }
    const title = variant.name || variant.sku;
    const price = this.money.transform(variant.price.amount_minor, variant.price.currency);
    return `${title} - ${price} (stock ${variant.stock_quantity})`;
  }

  protected setVariant(ev: Event): void {
    const value = (ev.target as HTMLSelectElement | null)?.value ?? '';
    this.selectedId.set(value);
  }

  protected setQuantity(ev: Event): void {
    const raw = (ev.target as HTMLInputElement | null)?.value ?? '1';
    const parsed = Number.parseInt(raw, 10);
    this.qty.set(String(Number.isFinite(parsed) && parsed > 0 ? parsed : 1));
  }

  protected incrementQuantity(): void {
    const current = Number.parseInt(this.qty(), 10) || 1;
    this.qty.set(String(current + 1));
  }

  protected decrementQuantity(): void {
    const current = Number.parseInt(this.qty(), 10) || 1;
    this.qty.set(String(Math.max(1, current - 1)));
  }

  protected async addToCart(): Promise<void> {
    const variantId = this.selectedId();
    if (!variantId) {
      return;
    }
    this.isAdding.set(true);
    this.noticeText.set('');
    this.errorText.set('');
    try {
      await this.cartStore.addLine(variantId, Number.parseInt(this.qty(), 10) || 1);
      this.noticeText.set('Added to cart.');
      this.cartStore.openDrawer();
    } catch (err) {
      this.errorText.set(formatApiError(err));
    } finally {
      this.isAdding.set(false);
    }
  }

  private activeVariant() {
    const id = this.selectedId();
    return this.catalog.product()?.variants?.find((item) => item.id === id) ?? null;
  }
}
