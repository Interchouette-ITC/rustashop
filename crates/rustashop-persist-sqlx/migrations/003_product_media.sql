-- Product images stored on a local media volume (issue #402).
-- Rows link files to products with ordering, cover flag, and alt text.

CREATE TABLE product_media (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES product (id) ON DELETE CASCADE,
    storage_key TEXT NOT NULL UNIQUE,
    mime_type TEXT NOT NULL CHECK (mime_type IN ('image/jpeg', 'image/png', 'image/webp', 'image/gif')),
    byte_size BIGINT NOT NULL CHECK (byte_size > 0),
    alt_text TEXT,
    position INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    is_cover BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX product_media_product_id_idx ON product_media (product_id, position, created_at);

CREATE UNIQUE INDEX product_media_one_cover_idx ON product_media (product_id) WHERE is_cover;
