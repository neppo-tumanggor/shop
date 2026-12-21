import {
  ClipboardList,
  LayoutDashboard,
  Package,
  Settings,
  Users,
  type LucideIcon,
} from "lucide-react";

import { messages } from "@/lib/messages";

/** Satu entri menu admin. */
export type NavItem = {
  href: string;
  label: string;
  icon: LucideIcon;
  /** Nama izin yang dibutuhkan, atau `authenticated` untuk semua admin yang sudah masuk. */
  permission: string;
  /** `false` sampai halaman spec-nya tersedia; menu tidak ditampilkan. */
  available: boolean;
};

/** Konfigurasi menu admin di satu tempat (R9.2). Tambah entri di sini saat spec halaman jadi. */
export const NAV: readonly NavItem[] = [
  {
    href: "/admin",
    label: messages.shell.nav.dashboard,
    icon: LayoutDashboard,
    permission: "authenticated",
    available: true,
  },
  {
    href: "/admin/pesanan",
    label: messages.shell.nav.orders,
    icon: ClipboardList,
    permission: "orders.read",
    available: false,
  },
  {
    href: "/admin/produk",
    label: messages.shell.nav.products,
    icon: Package,
    permission: "products.read",
    available: false,
  },
  {
    href: "/admin/pengguna",
    label: messages.shell.nav.users,
    icon: Users,
    permission: "users.manage",
    available: false,
  },
  {
    href: "/admin/pengaturan",
    label: messages.shell.nav.settings,
    icon: Settings,
    permission: "settings.store",
    available: false,
  },
];

/**
 * Menu yang boleh ditampilkan: halamannya sudah tersedia dan izinnya dimiliki
 * (atau `authenticated`). Fungsi murni.
 */
export function visibleNav(nav: readonly NavItem[], permissions: ReadonlySet<string>): NavItem[] {
  return nav.filter(
    (item) =>
      item.available && (item.permission === "authenticated" || permissions.has(item.permission)),
  );
}
