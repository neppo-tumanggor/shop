import { clsx, type ClassValue } from "clsx";

/** Menggabungkan nama kelas kondisional menjadi satu string. */
export function cn(...inputs: ClassValue[]): string {
  return clsx(inputs);
}
