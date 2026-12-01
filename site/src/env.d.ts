/// <reference types="astro/client" />

interface ImportMetaEnv {
  /** Base URL of the checkout/license service (no trailing slash). Default http://localhost:4340 */
  readonly PUBLIC_API_BASE?: string;
}
interface ImportMeta {
  readonly env: ImportMetaEnv;
}
