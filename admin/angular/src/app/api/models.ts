/** Money JSON from the Commerce API. */
export interface MoneyDto {
  amount_minor: number;
  currency: string;
}

/** Order JSON from admin list/PATCH. */
export interface OrderDto {
  id: string;
  number: string;
  cart_id: string | null;
  state: string;
  payment_status: string;
  currency: string;
  items_total: MoneyDto;
  total: MoneyDto;
}

/** Admin order list body. */
export interface OrderListDto {
  items: OrderDto[];
}

/** Category JSON from admin list. */
export interface CategoryDto {
  id: string;
  parent_id: string | null;
  slug: string;
  name: string;
}

/** Admin category list body. */
export interface CategoryListDto {
  items: CategoryDto[];
}

/** Body for creating a category. */
export interface CreateCategoryRequestDto {
  name: string;
  slug?: string | null;
  parent_id?: string | null;
}

/** Body for updating or moving a category. */
export interface PatchCategoryRequestDto {
  name?: string;
  slug?: string;
  parent_id?: string | null;
}

/** Variant JSON nested under product detail. */
export interface ProductVariantDto {
  id: string;
  product_id: string;
  sku: string;
  name: string | null;
  price: MoneyDto;
  stock_quantity: number;
}

/** Product JSON from admin list. */
export interface ProductDto {
  id: string;
  category_id: string | null;
  slug: string;
  name: string;
  description: string | null;
  enabled: boolean;
}

/** Product JSON including variants from admin GET/POST/PUT/PATCH. */
export interface ProductDetailDto extends ProductDto {
  variants: ProductVariantDto[];
}

/** Admin product list body. */
export interface ProductListDto {
  items: ProductDto[];
}

/** Body for creating a variant. */
export interface CreateVariantRequestDto {
  sku: string;
  name: string | null;
  price_minor: number;
  currency: string;
  stock_quantity: number;
}

/** Body for creating a product with initial variants. */
export interface CreateProductRequestDto {
  name: string;
  slug?: string | null;
  description?: string | null;
  category_id?: string | null;
  enabled?: boolean;
  variants: CreateVariantRequestDto[];
}

/** Variant upsert entry inside a product update payload. */
export interface UpsertVariantRequestDto {
  id?: string;
  sku?: string;
  name?: string | null;
  price_minor?: number;
  currency?: string;
  stock_quantity?: number;
}

/** Body for updating a product (PUT/PATCH). */
export interface PatchProductRequestDto {
  name?: string;
  slug?: string;
  description?: string | null;
  category_id?: string | null;
  enabled?: boolean;
  variants?: UpsertVariantRequestDto[];
}

/** Allowed fulfillment statuses for PATCH. */
export const ORDER_STATUSES = ['placed', 'paid', 'shipped', 'cancelled'] as const;

export type OrderStatus = (typeof ORDER_STATUSES)[number];
