import { api, call } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

/** Profil sendiri beserta CSRF_Token baru. */
export type MeResponse = components["schemas"]["MeResponse"];

/**
 * `GET /admin/me`. Satu-satunya pemanggil yang diizinkan adalah `AdminSessionProvider`
 * karena pemanggilan ini memutar CSRF_Token (SPEC-006).
 */
export const fetchMe = () => call(() => api.GET("/admin/me"));
