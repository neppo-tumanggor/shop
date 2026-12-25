import type { MetadataRoute } from "next";

import { siteOrigin } from "@/lib/site";

/** Mesin pencari boleh menjelajah toko, bukan admin, API, atau rute internal. */
export default function robots(): MetadataRoute.Robots {
  return {
    rules: { userAgent: "*", allow: "/", disallow: ["/admin", "/api", "/internal", "/cari"] },
    sitemap: `${siteOrigin()}/sitemap.xml`,
  };
}
