import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';

import { AdminMediaApi, type ProductMediaDto } from '@rustashop/admin-api';

describe('AdminMediaApi', () => {
  let api: AdminMediaApi;
  let http: HttpTestingController;

  const image: ProductMediaDto = {
    id: 'm1',
    product_id: 'p1',
    url: '/v1/media/m1',
    mime_type: 'image/png',
    byte_size: 12,
    alt_text: 'Front',
    position: 0,
    is_cover: true,
  };

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    api = TestBed.inject(AdminMediaApi);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    http.verify();
  });

  it('lists product images with bearer auth', async () => {
    const promise = api.list('tok', 'p 1');
    const req = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p%201/media') && r.method === 'GET');
    expect(req.request.headers.get('Authorization')).toBe('Bearer tok');
    req.flush({ items: [image] });
    expect((await promise).items).toEqual([image]);
  });

  it('uploads a file with and without alt text', async () => {
    const file = new File([new Uint8Array([1, 2, 3])], 'front.png', { type: 'image/png' });

    const withAlt = api.upload('tok', 'p1', file, '  Front  ');
    const reqAlt = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p1/media') && r.method === 'POST');
    expect(reqAlt.request.headers.get('Authorization')).toBe('Bearer tok');
    const formAlt = reqAlt.request.body as FormData;
    expect(formAlt.get('alt_text')).toBe('Front');
    expect((formAlt.get('file') as File).name).toBe('front.png');
    reqAlt.flush(image);
    expect(await withAlt).toEqual(image);

    const noAlt = api.upload('tok', 'p1', file, '   ');
    const reqNoAlt = http.expectOne((r) => r.url.endsWith('/v1/admin/products/p1/media') && r.method === 'POST');
    expect((reqNoAlt.request.body as FormData).has('alt_text')).toBe(false);
    reqNoAlt.flush(image);
    expect(await noAlt).toEqual(image);
  });

  it('patches, reorders, and deletes images', async () => {
    const patchPromise = api.patch('tok', 'p1', 'm 1', { alt_text: 'Back', is_cover: false });
    const patchReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/products/p1/media/m%201') && r.method === 'PATCH',
    );
    expect(patchReq.request.headers.get('Authorization')).toBe('Bearer tok');
    expect(patchReq.request.body).toEqual({ alt_text: 'Back', is_cover: false });
    patchReq.flush({ ...image, alt_text: 'Back', is_cover: false });
    expect((await patchPromise).alt_text).toBe('Back');

    const reorderPromise = api.reorder('tok', 'p1', ['m2', 'm1']);
    const reorderReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/products/p1/media') && r.method === 'PATCH',
    );
    expect(reorderReq.request.headers.get('Authorization')).toBe('Bearer tok');
    expect(reorderReq.request.body).toEqual({ ids: ['m2', 'm1'] });
    reorderReq.flush({ items: [image] });
    expect((await reorderPromise).items).toEqual([image]);

    const deletePromise = api.delete('tok', 'p1', 'm1');
    const deleteReq = http.expectOne(
      (r) => r.url.endsWith('/v1/admin/products/p1/media/m1') && r.method === 'DELETE',
    );
    expect(deleteReq.request.headers.get('Authorization')).toBe('Bearer tok');
    deleteReq.flush(null, { status: 204, statusText: 'No Content' });
    await deletePromise;
  });

  it('resolves media paths for img src', () => {
    expect(api.imageSrc('/v1/media/m1')).toMatch(/\/v1\/media\/m1$/);
  });
});
