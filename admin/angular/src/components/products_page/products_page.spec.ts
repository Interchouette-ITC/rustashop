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
    expect(parsePriceToMinor('99999999999999999999.00')).toBeNull();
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

    const listPromise = api.list('tok', 25);
    const listReq = http.expectOne((r) => r.url.endsWith('/v1/admin/products') && r.method === 'GET');
    expect(listReq.request.params.get('limit')).toBe('25');
    listReq.flush({ items: [] });
    expect((await listPromise).items).toEqual([]);

    const getPromise = api.get('tok', 'p1');
    const getReq = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p1') && r.method === 'GET');
    expect(getReq.request.headers.get('Authorization')).toBe('Bearer tok');
    getReq.flush({
      id: 'p1',
      category_id: null,
      slug: 'mug',
      name: 'Mug',
      description: null,
      enabled: true,
      variants: [],
    });
    expect((await getPromise).slug).toBe('mug');

    const patchPromise = api.patch('tok', 'p1', { name: 'Mug XL' });
    const patchReq = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p1') && r.method === 'PATCH');
    expect(patchReq.request.body).toEqual({ name: 'Mug XL' });
    patchReq.flush({
      id: 'p1',
      category_id: null,
      slug: 'mug',
      name: 'Mug XL',
      description: null,
      enabled: true,
      variants: [],
    });
    expect((await patchPromise).name).toBe('Mug XL');

    const createVarPromise = api.createVariant('tok', 'p1', {
      sku: 'MUG-XL',
      name: 'XL',
      price_minor: 1500,
      currency: 'EUR',
      stock_quantity: 2,
    });
    const createVarReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/products/p1/variants') && r.method === 'POST',
    );
    expect(createVarReq.request.headers.get('Authorization')).toBe('Bearer tok');
    createVarReq.flush({
      id: 'v2',
      product_id: 'p1',
      sku: 'MUG-XL',
      name: 'XL',
      price_minor: 1500,
      currency: 'EUR',
      stock_quantity: 2,
    });
    expect((await createVarPromise).id).toBe('v2');

    const delVarPromise = api.deleteVariant('tok', 'p1', 'v2');
    const delVarReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/products/p1/variants/v2') && r.method === 'DELETE',
    );
    expect(delVarReq.request.headers.get('Authorization')).toBe('Bearer tok');
    delVarReq.flush(null, { status: 204, statusText: 'No Content' });
    await delVarPromise;
  });

  it('creates, patches, and deletes categories with bearer auth', async () => {
    const created = {
      id: 'c1',
      parent_id: null,
      slug: 'mugs',
      name: 'Mugs',
    };

    const createPromise = api.createCategory('tok', { name: 'Mugs', slug: 'mugs' });
    const createReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/categories') && r.method === 'POST',
    );
    expect(createReq.request.headers.get('Authorization')).toBe('Bearer tok');
    expect(createReq.request.body).toEqual({ name: 'Mugs', slug: 'mugs' });
    createReq.flush(created);
    expect(await createPromise).toEqual(created);

    const patchPromise = api.patchCategory('tok', 'c1', { name: 'Cups', parent_id: 'c0' });
    const patchReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/categories/c1') && r.method === 'PATCH',
    );
    expect(patchReq.request.headers.get('Authorization')).toBe('Bearer tok');
    expect(patchReq.request.body).toEqual({ name: 'Cups', parent_id: 'c0' });
    patchReq.flush({ ...created, parent_id: 'c0', name: 'Cups' });
    expect((await patchPromise).name).toBe('Cups');
    expect((await patchPromise).parent_id).toBe('c0');

    const delPromise = api.deleteCategory('tok', 'c1');
    const delReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/categories/c1') && r.method === 'DELETE',
    );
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
