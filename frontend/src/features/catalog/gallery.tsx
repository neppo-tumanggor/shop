"use client";

import { ChevronLeft, ChevronRight, ImageOff } from "lucide-react";
import Image from "next/image";
import { useRef, useState, type KeyboardEvent } from "react";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

import type { ProductImage } from "./types";

/** Ukuran gambar utama menurut tata letak (penuh di ponsel, separuh di desktop). */
const MAIN_SIZES = "(min-width: 1024px) 560px, 100vw";

/**
 * Galeri produk: jalur geser (scroll-snap) untuk layar sentuh, gambar kecil untuk berpindah, dan
 * panah kiri/kanan di keyboard. Ruangnya persegi dan tetap sehingga tata letak tidak bergeser saat
 * gambar dimuat (R7.2); gambar pertama dimuat lebih awal, sisanya malas (R9.2).
 */
export function Gallery({ images, name }: { images: readonly ProductImage[]; name: string }) {
  const track = useRef<HTMLDivElement>(null);
  const [index, setIndex] = useState(0);
  const m = messages.store.product;

  if (images.length === 0) {
    return (
      <div
        role="img"
        aria-label={m.noImage}
        className="flex aspect-square w-full items-center justify-center rounded-card border border-border bg-surface text-text-muted"
      >
        <ImageOff aria-hidden="true" className="size-12" />
      </div>
    );
  }

  function go(next: number) {
    const clamped = Math.min(Math.max(next, 0), images.length - 1);
    setIndex(clamped);
    const element = track.current;
    if (element && typeof element.scrollTo === "function") {
      element.scrollTo({ left: clamped * element.clientWidth, behavior: "smooth" });
    }
  }

  function onScroll() {
    const element = track.current;
    if (!element || element.clientWidth === 0) return;
    const current = Math.round(element.scrollLeft / element.clientWidth);
    if (current !== index) setIndex(current);
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === "ArrowRight") {
      event.preventDefault();
      go(index + 1);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      go(index - 1);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="relative">
        <div
          ref={track}
          role="region"
          aria-label={m.gallery}
          aria-roledescription="carousel"
          tabIndex={0}
          onScroll={onScroll}
          onKeyDown={onKeyDown}
          className="flex aspect-square w-full snap-x snap-mandatory overflow-x-auto rounded-card border border-border bg-surface [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          {images.map((image, i) => (
            <div
              key={image.url}
              aria-hidden={i === index ? undefined : true}
              className="relative size-full shrink-0 snap-center"
            >
              <Image
                src={image.url}
                alt={image.alt ?? name}
                fill
                sizes={MAIN_SIZES}
                preload={i === 0}
                loading={i === 0 ? "eager" : "lazy"}
                className="object-contain"
              />
            </div>
          ))}
        </div>
        {images.length > 1 ? (
          <>
            <button
              type="button"
              aria-label={m.galleryPrevious}
              disabled={index === 0}
              onClick={() => {
                go(index - 1);
              }}
              className="absolute top-1/2 left-2 inline-flex size-11 -translate-y-1/2 items-center justify-center rounded-pill bg-bg/90 shadow-sm disabled:opacity-40"
            >
              <ChevronLeft aria-hidden="true" className="size-5" />
            </button>
            <button
              type="button"
              aria-label={m.galleryNext}
              disabled={index === images.length - 1}
              onClick={() => {
                go(index + 1);
              }}
              className="absolute top-1/2 right-2 inline-flex size-11 -translate-y-1/2 items-center justify-center rounded-pill bg-bg/90 shadow-sm disabled:opacity-40"
            >
              <ChevronRight aria-hidden="true" className="size-5" />
            </button>
          </>
        ) : null}
      </div>
      {images.length > 1 ? (
        <ul aria-label={m.galleryThumbnails} className="flex gap-2 overflow-x-auto pb-1">
          {images.map((image, i) => (
            <li key={image.url}>
              <button
                type="button"
                aria-label={m.galleryThumb(i + 1, images.length)}
                aria-current={i === index ? "true" : undefined}
                onClick={() => {
                  go(i);
                }}
                className={cn(
                  "relative block size-16 overflow-hidden rounded-field border-2 pointer-coarse:size-[4.5rem]",
                  i === index ? "border-primary" : "border-border",
                )}
              >
                <Image
                  src={image.url}
                  alt=""
                  fill
                  sizes="72px"
                  loading="lazy"
                  className="object-cover"
                />
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
