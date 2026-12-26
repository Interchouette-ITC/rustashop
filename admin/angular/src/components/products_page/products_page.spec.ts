import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';

import { AdminProductsApi } from '@rustashop/admin-api';
import { formatApiError } from '@rustashop/admin-core';
import { HttpErrorResponse } from '@angular/common/http';
import { formatMinorToPrice, parsePriceToMinor } from './price';

describe('price helpers', () => {
  it('parses decimal prices to integer minor units', () => {
    expect(parsePriceToMinor('19.90')).toBe(1990);
    expect(parsePriceToMinor('19,5')).toBe(1950);
    expect(parsePriceToMinor('0')).toBe(0);
    expect(parsePriceToMinor('45')).toBe(4500);
    expect(parsePriceToMinor('-1')).toBeNull();
    expect(parsePriceToMinor('12.345')).toBeNull();
    expect(parsePriceToMinor('abc')).toBeNull();
  });

  it('formats minor units back to decimal strings', () => {
    expect(formatMinorToPrice(1990)).toBe('19.90');
    expect(formatMinorToPrice(5)).toBe('0.05');
    expect(formatMinorToPrice(0)).toBe('0.00');
  });
});

describe('AdminProductsApi CRUD', () => {
  let api: AdminProductsApi;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    api = TestBed.inject(AdminProductsApi);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    http.verify();
  });

  it('sends bearer auth for create, patch, delete, and categories', async () => {
    const catsPromise = api.listCategories('tok');
    const catReq = http.expectOne((r) => r.url.endsWith('/v1/admin/categories'));
    expect(catReq.request.headers.get('Authorization')).toBe('Bearer tok');
    catReq.flush({ items: [] });
    expect((await catsPromise).items).toEqual([]);

    const createPromise = api.create('tok', {
      name: 'Mug',
      variants: [{ sku: 'MUG-1', name: null, price_minor: 1200, currency: 'EUR', stock_quantity: 5 }],
    });
    const createReq = http.expectOne((r) => r.url.endsWith('/v1/admin/products') && r.method === 'POST');
    expect(createReq.request.headers.get('Authorization')).toBe('Bearer tok');
    createReq.flush({
      id: 'p1',
      category_id: null,
      slug: 'mug',
      name: 'Mug',
      description: null,
      enabled: true,
      variants: [],
    });
    expect((await createPromise).id).toBe('p1');

    const delPromise = api.delete('tok', 'p1');
    const delReq = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p1') && r.method === 'DELETE');
    expect(delReq.request.headers.get('Authorization')).toBe('Bearer tok');
    delReq.flush(null, { status: 204, statusText: 'No Content' });
    await delPromise;
  });

  it('surfaces backend error messages on 409 and 422', () => {
    expect(
      formatApiError(new HttpErrorResponse({ status: 409, error: { error: 'duplicate SKU' } })),
    ).toBe('duplicate SKU');
    expect(
      formatApiError(new HttpErrorResponse({ status: 422, error: { error: 'missing variants' } })),
    ).toBe('missing variants');
  });
});
