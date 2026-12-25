import { ProductCard } from "./product-card";
import type { ProductCard as Card } from "./types";

/** Jumlah kartu pertama yang gambarnya dimuat lebih awal (baris pertama). */
const PRELOAD_COUNT = 2;

/** Grid kartu: 2, 3, 4, dan 5 kolom pada ponsel, tablet, laptop, dan desktop (R2.5). */
export function ProductGrid({ products, label }: { products: readonly Card[]; label?: string }) {
  return (
    <ul
      aria-label={label}
      className="grid grid-cols-2 gap-x-3 gap-y-6 sm:grid-cols-3 sm:gap-x-4 lg:grid-cols-4 xl:grid-cols-5"
    >
      {products.map((product, index) => (
        <li key={product.id}>
          <ProductCard product={product} preload={index < PRELOAD_COUNT} />
        </li>
      ))}
    </ul>
  );
}
