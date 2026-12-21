"use client";

import { usePathname, useRouter } from "next/navigation";
import {
  createContext,
  use,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { adminLogout, type PrincipalView, type SignedInResponse } from "@/lib/api/admin";
import { onProblem } from "@/lib/api/client";
import { setCsrfRefresher, setCsrfToken } from "@/lib/api/csrf";
import type { ApiProblem, Result } from "@/lib/api/problem";
import { LOGIN_PATH, safeNext } from "@/lib/security";

import { fetchMe, type MeResponse } from "./me";
import { hasPermission } from "./permissions";

/** Jalur halaman ganti kata sandi. */
export const CHANGE_PASSWORD_PATH = "/admin/ganti-kata-sandi";

/** Status sesi admin di klien; hanya hidup di memori proses. */
export type SessionState =
  | { status: "loading" }
  | { status: "anonymous" }
  | {
      status: "ready";
      principal: PrincipalView;
      permissions: ReadonlySet<string>;
      mustChangePassword: boolean;
    };

/** Nilai konteks sesi. */
export type AdminSession = SessionState & {
  /** Benar bila Principal memiliki izin tersebut. */
  can: (permission: string) => boolean;
  /** Menyimpan sesi dari login penuh; mengembalikan masalah bila profil gagal dimuat. */
  signIn: (response: SignedInResponse) => Promise<ApiProblem | undefined>;
  /** Keluar: memanggil logout, mengosongkan state, dan mengalihkan ke halaman masuk. */
  signOut: () => Promise<void>;
  /** Menandai kata sandi sudah diganti (tanpa memanggil ulang `/admin/me`). */
  passwordChanged: () => void;
};

const SessionContext = createContext<AdminSession | null>(null);

let inflight: Promise<Result<MeResponse>> | null = null;

/**
 * Memuat profil; panggilan serentak digabung menjadi satu permintaan (R7.2).
 * Diekspor untuk uji.
 */
export function loadMe(): Promise<Result<MeResponse>> {
  inflight ??= fetchMe().finally(() => {
    inflight = null;
  });
  return inflight;
}

function toReady(me: MeResponse): SessionState {
  return {
    status: "ready",
    principal: {
      id: me.id,
      name: me.name,
      email: me.email,
      role: me.role,
      must_change_password: me.must_change_password,
    },
    permissions: new Set(me.permissions),
    mustChangePassword: me.must_change_password,
  };
}

function isLoginPath(pathname: string): boolean {
  return pathname === LOGIN_PATH || pathname.startsWith(`${LOGIN_PATH}/`);
}

/**
 * Penyedia sesi admin. Menyimpan Principal, Permission, dan CSRF_Token hanya di memori.
 * Memuat `GET /admin/me` sekali per pemuatan halaman penuh (kecuali di halaman masuk) dan
 * menangani 401 / `PASSWORD_CHANGE_REQUIRED` dengan pengalihan.
 */
export function AdminSessionProvider({ children }: { children: ReactNode }) {
  const router = useRouter();
  const pathname = usePathname();
  const pathRef = useRef(pathname);
  const routerRef = useRef(router);
  const [state, setState] = useState<SessionState>(() =>
    isLoginPath(pathname) ? { status: "anonymous" } : { status: "loading" },
  );

  useEffect(() => {
    pathRef.current = pathname;
    routerRef.current = router;
  }, [pathname, router]);

  const redirectToLogin = useCallback((expired: boolean) => {
    const next = encodeURIComponent(safeNext(pathRef.current));
    routerRef.current.replace(`${LOGIN_PATH}?next=${next}${expired ? "&reason=expired" : ""}`);
  }, []);

  const refresh = useCallback(async (): Promise<ApiProblem | undefined> => {
    const result = await loadMe();
    if (result.problem) {
      setCsrfToken(null);
      setState({ status: "anonymous" });
      return result.problem;
    }
    setCsrfToken(result.data.csrf_token);
    setState(toReady(result.data));
    return undefined;
  }, []);

  useEffect(() => {
    if (isLoginPath(pathRef.current)) return;
    let cancelled = false;
    void loadMe().then((result) => {
      if (cancelled) return;
      if (result.problem) {
        setCsrfToken(null);
        setState({ status: "anonymous" });
        if (result.problem.status === 401) redirectToLogin(true);
        return;
      }
      setCsrfToken(result.data.csrf_token);
      setState(toReady(result.data));
    });
    return () => {
      cancelled = true;
    };
  }, [redirectToLogin]);

  // 401 pada permintaan terautentikasi dan wajib ganti kata sandi (R5.4, R7.5).
  useEffect(() => {
    return onProblem((problem) => {
      if (isLoginPath(pathRef.current)) return;
      if (problem.status === 401 && problem.code === "AUTH_REQUIRED") {
        setCsrfToken(null);
        setState({ status: "anonymous" });
        redirectToLogin(true);
      } else if (problem.status === 403 && problem.code === "PASSWORD_CHANGE_REQUIRED") {
        routerRef.current.replace(CHANGE_PASSWORD_PATH);
      }
    });
  }, [redirectToLogin]);

  // CSRF_INVALID: ambil token baru satu kali lalu pembungkus mengulang permintaan (design Error Handling).
  useEffect(() => {
    setCsrfRefresher(async () => {
      const result = await loadMe();
      if (result.problem) return false;
      setCsrfToken(result.data.csrf_token);
      return true;
    });
    return () => {
      setCsrfRefresher(null);
    };
  }, []);

  const signIn = useCallback(
    async (response: SignedInResponse): Promise<ApiProblem | undefined> => {
      setCsrfToken(response.csrf_token);
      setState({ status: "loading" });
      return refresh();
    },
    [refresh],
  );

  const signOut = useCallback(async () => {
    try {
      await adminLogout();
    } finally {
      setCsrfToken(null);
      setState({ status: "anonymous" });
      routerRef.current.replace(LOGIN_PATH);
    }
  }, []);

  const passwordChanged = useCallback(() => {
    setState((current) =>
      current.status === "ready"
        ? {
            ...current,
            mustChangePassword: false,
            principal: { ...current.principal, must_change_password: false },
          }
        : current,
    );
  }, []);

  const value = useMemo<AdminSession>(
    () => ({
      ...state,
      can: (permission) => state.status === "ready" && hasPermission(state.permissions, permission),
      signIn,
      signOut,
      passwordChanged,
    }),
    [state, signIn, signOut, passwordChanged],
  );

  return <SessionContext value={value}>{children}</SessionContext>;
}

/** Hook konteks sesi admin; hanya di dalam `AdminSessionProvider`. */
export function useAdminSession(): AdminSession {
  const value = use(SessionContext);
  if (!value) throw new Error("useAdminSession harus dipakai di dalam AdminSessionProvider");
  return value;
}
