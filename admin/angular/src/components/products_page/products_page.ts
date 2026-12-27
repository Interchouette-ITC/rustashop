import { Component, effect, inject, signal } from "@angular/core";

import {
  AdminMediaApi,
  AdminProductsApi,
  type ProductMediaDto,
  type CategoryDto,
  type ProductDto,
  type ProductVariantDto,
} from "@rustashop/admin-api";
import { AdminTokenStore, formatApiError } from "@rustashop/admin-core";
import {
  template as productsPageTpl,
  styles as productsPageStyles,
} from "@generated/products_page.ng";
import { formatMinorToPrice, parsePriceToMinor } from "./price";

interface VariantDraft {
  key: string;
  id: string | null;
  sku: string;
  name: string;
  priceText: string;
  currency: string;
  stockText: string;
}

/** Admin catalog CRUD page (shared template with Leptos/Serenade host). */
@Component({
  selector: "rs-products-page",
  template: productsPageTpl,
  styles: productsPageStyles,
})
export class ProductsPage {
  private readonly api = inject(AdminProductsApi);
  private readonly mediaApi = inject(AdminMediaApi);
  private readonly tokens = inject(AdminTokenStore);

  private readonly products = signal<ProductDto[]>([]);
  private readonly categories = signal<CategoryDto[]>([]);
  private readonly isBusy = signal(false);
  private readonly errorText = signal<string | null>(null);
  private readonly noticeText = signal<string | null>(null);
  private readonly editing = signal(false);
  private readonly editingProductId = signal<string | null>(null);
  private readonly confirmDeleteId = signal<string | null>(null);
  private readonly confirmDeleteVariantKey = signal<string | null>(null);
  private readonly editingCategory = signal(false);
  private readonly editingCategoryId = signal<string | null>(null);
  private readonly confirmDeleteCategoryId = signal<string | null>(null);
  private readonly catNameDraft = signal("");
  private readonly catSlugDraft = signal("");
  private readonly catParentDraft = signal("");

  private readonly nameDraft = signal("");
  private readonly slugDraft = signal("");
  private readonly descriptionDraft = signal("");
  private readonly categoryDraft = signal("");
  private readonly enabledDraft = signal(true);
  private readonly variantDrafts = signal<VariantDraft[]>([]);
  private nextVariantKey = 1;
  private readonly media = signal<ProductMediaDto[]>([]);
  private readonly mediaAltDraftText = signal("");
  private pendingMediaFile: File | null = null;

  protected readonly hasToken = this.tokens.hasToken;

  protected get hasError(): boolean {
    return !!this.errorText();
  }

  protected get errorMessage(): string {
    return this.errorText() ?? "";
  }

  protected get hasNotice(): boolean {
    return !!this.noticeText();
  }

  protected get noticeMessage(): string {
    return this.noticeText() ?? "";
  }

  protected get busy(): boolean {
    return this.isBusy();
  }

  protected get canShowActions(): boolean {
    return this.hasToken();
  }

  protected get loading(): boolean {
    return this.isBusy() && this.products().length === 0 && this.hasToken() && !this.editing();
  }

  protected get needsToken(): boolean {
    return !this.hasToken();
  }

  protected get empty(): boolean {
    return this.hasToken() && !this.isBusy() && this.products().length === 0 && !this.editing();
  }

  protected get hasProducts(): boolean {
    return this.hasToken() && this.products().length > 0;
  }

  protected get isEditing(): boolean {
    return this.hasToken() && this.editing();
  }

  protected get editorTitle(): string {
    return this.editingProductId() ? "Edit product" : "New product";
  }

  protected get productIds(): string[] {
    return this.products().map((product) => product.id);
  }

  protected get categoryIds(): string[] {
    return this.categories().map((cat) => cat.id);
  }

  protected get draftName(): string {
    return this.nameDraft();
  }

  protected get draftSlug(): string {
    return this.slugDraft();
  }

  protected get draftDescription(): string {
    return this.descriptionDraft();
  }

  protected get draftCategoryId(): string {
    return this.categoryDraft();
  }

  protected get draftEnabledValue(): string {
    return this.enabledDraft() ? "true" : "false";
  }

  protected get variantKeys(): string[] {
    return this.variantDrafts().map((row) => row.key);
  }

  constructor() {
    effect(() => {
      if (this.tokens.hasToken()) {
        void this.reload();
      } else {
        this.products.set([]);
        this.categories.set([]);
        this.editing.set(false);
        this.editingProductId.set(null);
        this.editingCategory.set(false);
        this.editingCategoryId.set(null);
        this.confirmDeleteCategoryId.set(null);
        this.errorText.set(null);
        this.noticeText.set(null);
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
    return product.enabled ? "enabled" : "disabled";
  }

  protected productStatusClass(id: string): string {
    const product = this.products().find((item) => item.id === id);
    return product?.enabled ? "admin__badge admin__badge--on" : "admin__badge admin__badge--off";
  }

  protected productToggleLabel(id: string): string {
    const product = this.products().find((item) => item.id === id);
    return product?.enabled ? "Disable" : "Enable";
  }

  protected productDeleteLabel(id: string): string {
    return this.confirmDeleteId() === id ? "Confirm delete" : "Delete";
  }

  protected productCategoryName(id: string): string {
    const catId = this.products().find((item) => item.id === id)?.category_id;
    if (!catId) {
      return "—";
    }
    return this.categoryName(catId) || "—";
  }

  protected get isEditingCategory(): boolean {
    return this.hasToken() && this.editingCategory();
  }

  protected get hasCategories(): boolean {
    return this.hasToken() && this.categories().length > 0;
  }

  protected get emptyCategories(): boolean {
    return this.hasToken() && !this.isBusy() && this.categories().length === 0 && !this.editingCategory();
  }

  protected get catEditorTitle(): string {
    return this.editingCategoryId() ? "Edit category" : "New category";
  }

  protected get catSaveLabel(): string {
    return this.editingCategoryId() ? "Save category" : "Create category";
  }

  protected get catDraftName(): string {
    return this.catNameDraft();
  }

  protected get catDraftSlug(): string {
    return this.catSlugDraft();
  }

  protected get catDraftParentId(): string {
    return this.catParentDraft();
  }

  protected get parentCategoryIds(): string[] {
    const editingId = this.editingCategoryId();
    return this.categories()
      .filter((cat) => cat.id !== editingId)
      .map((cat) => cat.id);
  }

  protected categoryName(catId: string): string {
    return this.categories().find((cat) => cat.id === catId)?.name ?? "";
  }

  protected categorySlug(catId: string): string {
    return this.categories().find((cat) => cat.id === catId)?.slug ?? "";
  }

  protected categoryParentName(catId: string): string {
    const parentId = this.categories().find((cat) => cat.id === catId)?.parent_id;
    if (!parentId) {
      return "Root";
    }
    return this.categoryName(parentId) || "—";
  }

  protected categoryDeleteLabel(catId: string): string {
    return this.confirmDeleteCategoryId() === catId ? "Confirm delete" : "Delete";
  }

  protected startCreateCategory(): void {
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteCategoryId.set(null);
    this.editingCategoryId.set(null);
    this.catNameDraft.set("");
    this.catSlugDraft.set("");
    this.catParentDraft.set("");
    this.editingCategory.set(true);
  }

  protected startEditCategory(catId: string): void {
    const cat = this.categories().find((item) => item.id === catId);
    if (!cat) {
      return;
    }
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteCategoryId.set(null);
    this.editingCategoryId.set(cat.id);
    this.catNameDraft.set(cat.name);
    this.catSlugDraft.set(cat.slug);
    this.catParentDraft.set(cat.parent_id ?? "");
    this.editingCategory.set(true);
  }

  protected cancelCategoryEdit(): void {
    this.editingCategory.set(false);
    this.editingCategoryId.set(null);
  }

  protected onCatNameInput(ev: Event): void {
    this.catNameDraft.set((ev.target as HTMLInputElement).value);
  }

  protected onCatSlugInput(ev: Event): void {
    this.catSlugDraft.set((ev.target as HTMLInputElement).value);
  }

  protected onCatParentChange(ev: Event): void {
    this.catParentDraft.set((ev.target as HTMLSelectElement).value);
  }

  protected async saveCategory(): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    const name = this.catNameDraft().trim();
    if (!name) {
      this.errorText.set("Category name is required.");
      return;
    }
    const slug = this.catSlugDraft().trim();
    const parentId = this.catParentDraft().trim() || null;
    const editingId = this.editingCategoryId();
    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    try {
      if (editingId) {
        await this.api.patchCategory(token, editingId, {
          name,
          slug: slug || undefined,
          parent_id: parentId,
        });
        this.noticeText.set("Category updated.");
      } else {
        await this.api.createCategory(token, {
          name,
          slug: slug || null,
          parent_id: parentId,
        });
        this.noticeText.set("Category created.");
      }
      this.editingCategory.set(false);
      this.editingCategoryId.set(null);
      await this.loadCatalog(token);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Category save failed"));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async deleteCategory(catId: string): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    if (this.confirmDeleteCategoryId() !== catId) {
      this.confirmDeleteCategoryId.set(catId);
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    try {
      await this.api.deleteCategory(token, catId);
      this.confirmDeleteCategoryId.set(null);
      if (this.editingCategoryId() === catId) {
        this.editingCategory.set(false);
        this.editingCategoryId.set(null);
      }
      this.noticeText.set("Category deleted.");
      await this.loadCatalog(token);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Category delete failed"));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected variantSku(key: string): string {
    return this.variantDrafts().find((row) => row.key === key)?.sku ?? "";
  }

  protected variantName(key: string): string {
    return this.variantDrafts().find((row) => row.key === key)?.name ?? "";
  }

  protected variantPrice(key: string): string {
    return this.variantDrafts().find((row) => row.key === key)?.priceText ?? "";
  }

  protected variantCurrency(key: string): string {
    return this.variantDrafts().find((row) => row.key === key)?.currency ?? "EUR";
  }

  protected variantStock(key: string): string {
    return this.variantDrafts().find((row) => row.key === key)?.stockText ?? "0";
  }

  protected variantRemoveLabel(key: string): string {
    const row = this.variantDrafts().find((item) => item.key === key);
    if (row?.id && this.confirmDeleteVariantKey() === key) {
      return "Confirm";
    }
    return "Remove";
  }

  protected onNameInput(ev: Event): void {
    this.nameDraft.set((ev.target as HTMLInputElement | null)?.value ?? "");
  }

  protected onSlugInput(ev: Event): void {
    this.slugDraft.set((ev.target as HTMLInputElement | null)?.value ?? "");
  }

  protected onDescriptionInput(ev: Event): void {
    this.descriptionDraft.set((ev.target as HTMLTextAreaElement | null)?.value ?? "");
  }

  protected onCategoryChange(ev: Event): void {
    this.categoryDraft.set((ev.target as HTMLSelectElement | null)?.value ?? "");
  }

  protected onEnabledChange(ev: Event): void {
    const value = (ev.target as HTMLSelectElement | null)?.value ?? "true";
    this.enabledDraft.set(value === "true");
  }

  protected onVariantSkuInput(key: string, ev: Event): void {
    this.updateVariantDraft(key, { sku: (ev.target as HTMLInputElement | null)?.value ?? "" });
  }

  protected onVariantNameInput(key: string, ev: Event): void {
    this.updateVariantDraft(key, { name: (ev.target as HTMLInputElement | null)?.value ?? "" });
  }

  protected onVariantPriceInput(key: string, ev: Event): void {
    this.updateVariantDraft(key, { priceText: (ev.target as HTMLInputElement | null)?.value ?? "" });
  }

  protected onVariantCurrencyInput(key: string, ev: Event): void {
    const val = ((ev.target as HTMLInputElement | null)?.value ?? "").toUpperCase();
    this.updateVariantDraft(key, { currency: val });
  }

  protected onVariantStockInput(key: string, ev: Event): void {
    this.updateVariantDraft(key, { stockText: (ev.target as HTMLInputElement | null)?.value ?? "0" });
  }

  protected startCreate(): void {
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteId.set(null);
    this.confirmDeleteVariantKey.set(null);
    this.editingProductId.set(null);
    this.nameDraft.set("");
    this.slugDraft.set("");
    this.descriptionDraft.set("");
    this.categoryDraft.set("");
    this.enabledDraft.set(true);
    this.variantDrafts.set([this.blankVariantDraft()]);
    this.editing.set(true);
  }

  protected async startEdit(id: string): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteId.set(null);
    this.confirmDeleteVariantKey.set(null);
    try {
      const detail = await this.api.get(token, id);
      this.editingProductId.set(detail.id);
      this.nameDraft.set(detail.name);
      this.slugDraft.set(detail.slug);
      this.descriptionDraft.set(detail.description ?? "");
      this.categoryDraft.set(detail.category_id ?? "");
      this.enabledDraft.set(detail.enabled);
      this.variantDrafts.set(detail.variants.map((variant) => this.draftFromVariant(variant)));
      this.media.set((await this.mediaApi.list(token, id)).items);
      this.editing.set(true);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to load product."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected cancelEdit(): void {
    this.editing.set(false);
    this.editingProductId.set(null);
    this.confirmDeleteVariantKey.set(null);
    this.errorText.set(null);
  }

  protected addVariantRow(): void {
    this.variantDrafts.update((rows) => [...rows, this.blankVariantDraft()]);
  }

  protected async removeVariantRow(key: string): Promise<void> {
    const row = this.variantDrafts().find((item) => item.key === key);
    if (!row) {
      return;
    }
    if (!row.id) {
      this.variantDrafts.update((rows) => rows.filter((item) => item.key !== key));
      return;
    }
    const productId = this.editingProductId();
    const token = this.tokens.token();
    if (!productId || !token) {
      return;
    }
    if (this.confirmDeleteVariantKey() !== key) {
      this.confirmDeleteVariantKey.set(key);
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.confirmDeleteVariantKey.set(null);
    try {
      await this.api.deleteVariant(token, productId, row.id);
      this.variantDrafts.update((rows) => rows.filter((item) => item.key !== key));
      this.noticeText.set("Variant deleted.");
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to delete variant."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async saveProduct(): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    const name = this.nameDraft().trim();
    if (!name) {
      this.errorText.set("Product name is required.");
      return;
    }
    const drafts = this.variantDrafts();
    const isCreate = !this.editingProductId();
    if (isCreate && drafts.length === 0) {
      this.errorText.set("Add at least one variant.");
      return;
    }

    const parsedVariants: {
      id?: string;
      sku: string;
      name: string | null;
      price_minor: number;
      currency: string;
      stock_quantity: number;
    }[] = [];

    for (const draft of drafts) {
      const sku = draft.sku.trim();
      if (!sku) {
        this.errorText.set("Each variant must have a SKU.");
        return;
      }
      const priceMinor = parsePriceToMinor(draft.priceText);
      if (priceMinor === null) {
        this.errorText.set(`Invalid price "${draft.priceText}". Use digits and up to 2 decimals.`);
        return;
      }
      const currency = draft.currency.trim().toUpperCase();
      if (!/^[A-Z]{3}$/.test(currency)) {
        this.errorText.set(`Invalid currency "${draft.currency}". Use a 3-letter ISO code.`);
        return;
      }
      const stock = Number.parseInt(draft.stockText, 10);
      if (!Number.isFinite(stock) || stock < 0) {
        this.errorText.set(`Invalid stock quantity "${draft.stockText}".`);
        return;
      }
      parsedVariants.push({
        ...(draft.id ? { id: draft.id } : {}),
        sku,
        name: draft.name.trim() || null,
        price_minor: priceMinor,
        currency,
        stock_quantity: stock,
      });
    }

    const slug = this.slugDraft().trim();
    const description = this.descriptionDraft().trim() || null;
    const categoryId = this.categoryDraft().trim() || null;
    const enabled = this.enabledDraft();

    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    try {
      const productId = this.editingProductId();
      if (!productId) {
        await this.api.create(token, {
          name,
          ...(slug ? { slug } : {}),
          description,
          category_id: categoryId,
          enabled,
          variants: parsedVariants,
        });
        this.noticeText.set("Product created.");
      } else {
        await this.api.patch(token, productId, {
          name,
          ...(slug ? { slug } : {}),
          description,
          category_id: categoryId,
          enabled,
          variants: parsedVariants,
        });
        this.noticeText.set("Product updated.");
      }
      this.editing.set(false);
      this.editingProductId.set(null);
      await this.loadCatalog(token);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to save product."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async toggleEnabled(id: string): Promise<void> {
    const token = this.tokens.token();
    const product = this.products().find((item) => item.id === id);
    if (!token || !product) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteId.set(null);
    try {
      const updated = await this.api.patch(token, id, { enabled: !product.enabled });
      this.products.update((rows) =>
        rows.map((row) =>
          row.id === updated.id
            ? {
                id: updated.id,
                category_id: updated.category_id,
                slug: updated.slug,
                name: updated.name,
                description: updated.description,
                enabled: updated.enabled,
              }
            : row,
        ),
      );
      this.noticeText.set(updated.enabled ? "Product enabled." : "Product disabled.");
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to update visibility."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async deleteProduct(id: string): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    if (this.confirmDeleteId() !== id) {
      this.confirmDeleteId.set(id);
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.noticeText.set(null);
    this.confirmDeleteId.set(null);
    try {
      await this.api.delete(token, id);
      if (this.editingProductId() === id) {
        this.editing.set(false);
        this.editingProductId.set(null);
      }
      this.products.update((rows) => rows.filter((row) => row.id !== id));
      this.noticeText.set("Product deleted.");
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to delete product."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async reload(): Promise<void> {
    const token = this.tokens.token();
    if (!token) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    this.confirmDeleteId.set(null);
    try {
      await this.loadCatalog(token);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to load products."));
      this.products.set([]);
    } finally {
      this.isBusy.set(false);
    }
  }

  private async loadCatalog(token: string): Promise<void> {
    const [page, cats] = await Promise.all([
      this.api.list(token),
      this.api.listCategories(token),
    ]);
    this.products.set(page.items);
    this.categories.set(cats.items);
  }

  private updateVariantDraft(key: string, patch: Partial<VariantDraft>): void {
    this.variantDrafts.update((rows) =>
      rows.map((row) => (row.key === key ? { ...row, ...patch } : row)),
    );
  }

  private blankVariantDraft(): VariantDraft {
    const key = `new-${this.nextVariantKey++}`;
    return {
      key,
      id: null,
      sku: "",
      name: "",
      priceText: "",
      currency: "EUR",
      stockText: "0",
    };
  }

  private draftFromVariant(variant: ProductVariantDto): VariantDraft {
    return {
      key: variant.id,
      id: variant.id,
      sku: variant.sku,
      name: variant.name ?? "",
      priceText: formatMinorToPrice(variant.price.amount_minor),
      currency: variant.price.currency,
      stockText: String(variant.stock_quantity),
    };
  }

  protected get isEditingExisting(): boolean {
    return this.editing() && !!this.editingProductId();
  }

  protected get mediaIds(): string[] {
    return this.media().map((item) => item.id);
  }

  protected get hasMedia(): boolean {
    return this.media().length > 0;
  }

  protected get emptyMedia(): boolean {
    return this.media().length === 0;
  }

  protected get mediaAltDraft(): string {
    return this.mediaAltDraftText();
  }

  private mediaById(id: string): ProductMediaDto | undefined {
    return this.media().find((item) => item.id === id);
  }

  protected mediaSrc(id: string): string {
    const item = this.mediaById(id);
    return item ? this.mediaApi.imageSrc(item.url) : "";
  }

  protected mediaAlt(id: string): string {
    return this.mediaById(id)?.alt_text ?? "";
  }

  protected mediaIsCover(id: string): boolean {
    return this.mediaById(id)?.is_cover ?? false;
  }

  protected onMediaFileChange(ev: Event): void {
    const input = ev.target as HTMLInputElement | null;
    this.pendingMediaFile = input?.files?.[0] ?? null;
  }

  protected onMediaAltInput(ev: Event): void {
    this.mediaAltDraftText.set((ev.target as HTMLInputElement | null)?.value ?? "");
  }

  private async reloadMedia(token: string, productId: string): Promise<void> {
    this.media.set((await this.mediaApi.list(token, productId)).items);
  }

  protected async uploadMedia(): Promise<void> {
    const token = this.tokens.token();
    const productId = this.editingProductId();
    const file = this.pendingMediaFile;
    if (!token || !productId) {
      return;
    }
    if (!file) {
      this.errorText.set("Choose an image file to upload.");
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      await this.mediaApi.upload(token, productId, file, this.mediaAltDraftText());
      await this.reloadMedia(token, productId);
      this.pendingMediaFile = null;
      this.mediaAltDraftText.set("");
      this.noticeText.set("Image uploaded.");
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to upload image."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async onMediaAltChange(id: string, ev: Event): Promise<void> {
    const token = this.tokens.token();
    const productId = this.editingProductId();
    if (!token || !productId) {
      return;
    }
    const alt = ((ev.target as HTMLInputElement | null)?.value ?? "").trim();
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      await this.mediaApi.patch(token, productId, id, { alt_text: alt ? alt : null });
      await this.reloadMedia(token, productId);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to update image."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async setMediaCover(id: string): Promise<void> {
    const token = this.tokens.token();
    const productId = this.editingProductId();
    if (!token || !productId) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      await this.mediaApi.patch(token, productId, id, { is_cover: true });
      await this.reloadMedia(token, productId);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to update image."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected moveMediaUp(id: string): Promise<void> {
    return this.moveMedia(id, -1);
  }

  protected moveMediaDown(id: string): Promise<void> {
    return this.moveMedia(id, 1);
  }

  protected async moveMedia(id: string, delta: number): Promise<void> {
    const token = this.tokens.token();
    const productId = this.editingProductId();
    if (!token || !productId) {
      return;
    }
    const ids = this.mediaIds;
    const index = ids.indexOf(id);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= ids.length) {
      return;
    }
    [ids[index], ids[target]] = [ids[target], ids[index]];
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      this.media.set((await this.mediaApi.reorder(token, productId, ids)).items);
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to reorder images."));
    } finally {
      this.isBusy.set(false);
    }
  }

  protected async deleteMedia(id: string): Promise<void> {
    const token = this.tokens.token();
    const productId = this.editingProductId();
    if (!token || !productId) {
      return;
    }
    this.isBusy.set(true);
    this.errorText.set(null);
    try {
      await this.mediaApi.delete(token, productId, id);
      await this.reloadMedia(token, productId);
      this.noticeText.set("Image deleted.");
    } catch (err) {
      this.errorText.set(formatApiError(err, "Failed to delete image."));
    } finally {
      this.isBusy.set(false);
    }
  }
}
