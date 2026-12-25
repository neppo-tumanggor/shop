import { deflateSync } from "node:zlib";

import { expect, type APIRequestContext } from "@playwright/test";

import { nextTotp, provisionOwner } from "./helpers";

function crc32(buffer: Buffer): number {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc ^= byte;
    for (let k = 0; k < 8; k++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Buffer): Buffer {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

/** PNG persegi satu warna, dibuat tanpa dependensi; cukup besar untuk memicu ukuran responsif. */
export function solidPng(size: number, rgb: [number, number, number]): Buffer {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array(size).fill(rgb).flat())]);
  const raw = Buffer.concat(Array.from({ length: size }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** Klien admin yang sudah masuk penuh; setiap permintaan pengubah memakai token CSRF. */
export type Admin = {
  request: APIRequestContext;
  post: <T = unknown>(path: string, data: unknown) => Promise<T>;
  patch: <T = unknown>(path: string, data: unknown) => Promise<T>;
  upload: (png: Buffer) => Promise<string>;
};

export async function signInAdmin(request: APIRequestContext, prefix: string): Promise<Admin> {
  const owner = await provisionOwner(request, prefix);
  // Batas masuk per IP (20 per 10 menit) dipakai bersama semua spesifikasi E2E, jadi sesi hasil
  // `provisionOwner` dipakai lagi bila masih sah dan masuk ulang hanya bila tidak.
  let csrf: string;
  const me = await request.get("/api/v1/admin/me");
  if (me.ok()) {
    csrf = ((await me.json()) as { csrf_token: string }).csrf_token;
  } else {
    const login = await request.post("/api/v1/admin/auth/login", {
      data: { email: owner.email, password: owner.password },
    });
    const { mfa_token: mfaToken } = (await login.json()) as { mfa_token: string };
    const signed = await request.post("/api/v1/admin/auth/totp", {
      data: { mfa_token: mfaToken, code: await nextTotp(owner.secret) },
    });
    expect(signed.status()).toBe(200);
    csrf = ((await signed.json()) as { csrf_token: string }).csrf_token;
  }
  const headers = { "X-CSRF-Token": csrf };
  const send = async <T>(method: "post" | "patch", path: string, data: unknown): Promise<T> => {
    const response = await request[method](`/api/v1${path}`, { headers, data });
    if (!response.ok())
      throw new Error(`${method} ${path}: ${String(response.status())} ${await response.text()}`);
    return (response.status() === 204 ? undefined : await response.json()) as T;
  };
  return {
    request,
    post: (path, data) => send("post", path, data),
    patch: (path, data) => send("patch", path, data),
    upload: async (png) => {
      const response = await request.post("/api/v1/admin/uploads/images", {
        headers,
        multipart: { file: { name: "gambar.png", mimeType: "image/png", buffer: png } },
      });
      if (!response.ok())
        throw new Error(`unggah: ${String(response.status())} ${await response.text()}`);
      return ((await response.json()) as { id: string }).id;
    },
  };
}

export type SeededProduct = { id: string; slug: string; name: string; variantIds: string[] };
export type Seeded = {
  admin: Admin;
  category: { id: string; slug: string; name: string };
  products: SeededProduct[];
  tag: string;
};

/**
 * Menyiapkan data toko lewat API admin (kategori, dua produk bergambar, satu produk dengan dua
 * varian, stok). `tag` unik agar pencarian dan slug tidak bentrok antar-jalankan.
 */
export async function seedStore(request: APIRequestContext, count = 3): Promise<Seeded> {
  const admin = await signInAdmin(request, "etalase");
  const tag = Math.random().toString(36).slice(2, 8);
  const name = `Kaos${tag}`;
  const category = await admin.post<{ id: string; slug: string }>("/admin/categories", {
    name,
    active: true,
  });
  const products: SeededProduct[] = [];
  for (let i = 1; i <= count; i++) {
    const image = await admin.upload(solidPng(900, [37, 99 + i, 235]));
    const productName = `Kemeja ${tag} ${String(i)}`;
    const created = await admin.post<{ id: string; slug: string; variants: { id: string }[] }>(
      "/admin/products",
      {
        name: productName,
        category_id: category.id,
        description: `Deskripsi ${productName}\nBaris kedua`,
        active: true,
        images: [{ id: image, alt: `Foto ${productName}` }],
        variants:
          i === 1
            ? [
                { price: 100000 + i, weight_gram: 200, options: [{ name: "Ukuran", value: "M" }] },
                { price: 120000 + i, weight_gram: 200, options: [{ name: "Ukuran", value: "L" }] },
              ]
            : [{ price: 100000 + i * 1000, weight_gram: 200, options: [] }],
      },
    );
    await admin.post("/admin/inventory/adjustments", {
      items: created.variants.map((variant, index) => ({
        variant_id: variant.id,
        delta: index === 0 ? 20 : 3,
        note: "stok awal uji",
      })),
    });
    products.push({
      id: created.id,
      slug: created.slug,
      name: productName,
      variantIds: created.variants.map((v) => v.id),
    });
  }
  return { admin, category: { id: category.id, slug: category.slug, name }, products, tag };
}
