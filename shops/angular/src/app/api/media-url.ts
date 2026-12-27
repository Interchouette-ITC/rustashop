import { environment } from '../../environments/environment';

/** Resolves an API-relative media path (/v1/media/{id}) against the API base (/api). */
export function mediaUrl(path: string): string {
  if (/^https?:\/\//.test(path)) {
    return path;
  }
  const base = environment.apiBaseUrl.replace(/\/$/, '');
  return base + (path.startsWith('/') ? path : '/' + path);
}
