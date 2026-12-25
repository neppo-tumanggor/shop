import type { Variant } from "./types";

/** Keadaan satu nilai pilihan di Variant_Picker (R8.4). */
export type ValueState = "ada" | "habis" | "tidak-ada";

function valueOf(variant: Variant, option: string): string | undefined {
  return variant.options.find((o) => o.name === option)?.value;
}

/** Jumlah pilihan (selain `except`) yang nilainya sama antara dua varian. */
function sharedOptions(a: Variant, b: Variant, except: string): number {
  return a.options.filter((o) => o.name !== except && valueOf(b, o.name) === o.value).length;
}

/** Varian awal: yang pertama berstok; bila semua habis, yang pertama (R8.1). */
export function initialVariant(variants: readonly Variant[]): Variant {
  const found = variants.find((v) => v.available > 0) ?? variants[0];
  if (!found) throw new RangeError("Produk tanpa varian tidak bisa ditampilkan");
  return found;
}

/**
 * Varian sesudah pembeli memilih `value` pada `option` (R8.3): kombinasi persis bila ada; bila
 * tidak, varian yang mempertahankan pilihan lain sebanyak mungkin, dengan yang berstok
 * didahulukan, lalu urutan. Nilai yang tidak dimiliki varian mana pun tidak mengubah apa pun.
 */
export function selectValue(
  variants: readonly Variant[],
  current: Variant,
  option: string,
  value: string,
): Variant {
  let best: { variant: Variant; shared: number; inStock: boolean } | undefined;
  for (const variant of variants) {
    if (valueOf(variant, option) !== value) continue;
    const candidate = {
      variant,
      shared: sharedOptions(variant, current, option),
      inStock: variant.available > 0,
    };
    if (
      !best ||
      candidate.shared > best.shared ||
      (candidate.shared === best.shared && candidate.inStock && !best.inStock)
    ) {
      best = candidate;
    }
  }
  return best?.variant ?? current;
}

/**
 * Keadaan sebuah nilai bila dipilih dengan pilihan lain yang sedang aktif: `tidak-ada` bila tidak
 * ada varian dengan kombinasi itu, `habis` bila ada tetapi stoknya 0, selain itu `ada` (R8.4).
 */
export function valueState(
  variants: readonly Variant[],
  current: Variant,
  option: string,
  value: string,
): ValueState {
  const exact = variants.find(
    (v) =>
      valueOf(v, option) === value &&
      v.options.every((o) => o.name === option || valueOf(current, o.name) === o.value),
  );
  if (!exact) return "tidak-ada";
  return exact.available > 0 ? "ada" : "habis";
}
