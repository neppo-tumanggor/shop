"use client";

import { ChevronsLeft, ChevronsRight, LogOut, Menu as MenuIcon } from "lucide-react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";

import { SkipLink } from "@/components/skip-link";
import { Button, Drawer, Skeleton } from "@/components/ui";
import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";
import { LOGIN_PATH } from "@/lib/security";
import { CHANGE_PASSWORD_PATH, useAdminSession } from "@/lib/session";

import { NAV, visibleNav, type NavItem } from "./nav";
import { UserMenu } from "./user-menu";

function NavList({
  items,
  pathname,
  labelClass,
  onNavigate,
}: {
  items: NavItem[];
  pathname: string;
  labelClass?: string;
  onNavigate?: () => void;
}) {
  return (
    <ul className="flex flex-col gap-1">
      {items.map(({ href, label, icon: Icon }) => {
        const active = href === "/admin" ? pathname === "/admin" : pathname.startsWith(href);
        return (
          <li key={href}>
            <Link
              href={href}
              aria-current={active ? "page" : undefined}
              {...(onNavigate ? { onClick: onNavigate } : {})}
              className={cn(
                "flex min-h-11 items-center gap-3 rounded-field px-3 font-medium",
                active ? "bg-primary text-primary-foreground" : "text-text hover:bg-surface",
              )}
            >
              <Icon aria-hidden="true" className="size-5 shrink-0" />
              <span className={labelClass}>{label}</span>
            </Link>
          </li>
        );
      })}
    </ul>
  );
}

function Chrome({
  children,
  items,
  pathname,
}: {
  children: ReactNode;
  items: NavItem[];
  pathname: string;
}) {
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [expanded, setExpanded] = useState(false);
  return (
    <div className="min-h-screen bg-surface">
      <SkipLink />
      <header className="sticky top-0 z-20 flex h-16 items-center gap-2 border-b border-border bg-bg px-4">
        <div className="md:hidden">
          <Drawer
            open={drawerOpen}
            onOpenChange={setDrawerOpen}
            side="left"
            title={messages.shell.adminNav}
            trigger={
              <Button variant="ghost" aria-label={messages.shell.openMenu}>
                <MenuIcon aria-hidden="true" className="size-5" />
              </Button>
            }
          >
            <nav aria-label={messages.shell.adminNav}>
              <NavList
                items={items}
                pathname={pathname}
                onNavigate={() => {
                  setDrawerOpen(false);
                }}
              />
            </nav>
          </Drawer>
        </div>
        <Link href="/admin" className="inline-flex min-h-11 items-center text-lg font-bold">
          {messages.store.name}
        </Link>
        <div className="ml-auto">
          <UserMenu />
        </div>
      </header>
      <div className="flex">
        <nav
          aria-label={messages.shell.adminNav}
          className={cn(
            "sticky top-16 hidden h-[calc(100vh-4rem)] shrink-0 flex-col gap-2 border-r border-border bg-bg p-3 md:flex lg:w-60",
            expanded ? "md:w-60" : "md:w-[4.5rem]",
          )}
        >
          <NavList
            items={items}
            pathname={pathname}
            labelClass={expanded ? "" : "md:sr-only lg:not-sr-only"}
          />
          <Button
            variant="ghost"
            size="sm"
            className="mt-auto lg:hidden"
            aria-label={expanded ? messages.shell.collapse : messages.shell.expand}
            aria-expanded={expanded}
            onClick={() => {
              setExpanded((value) => !value);
            }}
          >
            {expanded ? (
              <ChevronsLeft aria-hidden="true" className="size-5" />
            ) : (
              <ChevronsRight aria-hidden="true" className="size-5" />
            )}
          </Button>
        </nav>
        <main id="isi" className="mx-auto w-full min-w-0 max-w-7xl flex-1 p-4 md:p-6">
          {children}
        </main>
      </div>
    </div>
  );
}

function Pending() {
  return (
    <div
      className="mx-auto max-w-3xl space-y-4 p-6"
      role="status"
      aria-label={messages.shell.loadingSession}
    >
      <Skeleton className="h-10 w-1/2" />
      <Skeleton className="h-40 w-full" />
    </div>
  );
}

/**
 * Kerangka panel admin. Di halaman masuk hanya meneruskan isi; selain itu menampilkan navigasi
 * responsif (laci / sidebar ikon / sidebar penuh). Saat wajib ganti kata sandi, hanya halaman
 * itu dan tombol Keluar yang tersedia (R7.6).
 */
export function AdminShell({ children }: { children: ReactNode }) {
  const session = useAdminSession();
  const pathname = usePathname();
  const router = useRouter();
  const onLogin = pathname === LOGIN_PATH || pathname.startsWith(`${LOGIN_PATH}/`);
  const mustChange = session.status === "ready" && session.mustChangePassword;
  const onChangePage = pathname === CHANGE_PASSWORD_PATH;

  useEffect(() => {
    if (!onLogin && mustChange && !onChangePage) router.replace(CHANGE_PASSWORD_PATH);
  }, [onLogin, mustChange, onChangePage, router]);

  if (onLogin) return <>{children}</>;
  if (session.status !== "ready") return <Pending />;

  if (mustChange) {
    return (
      <div className="min-h-screen bg-surface">
        <SkipLink />
        <header className="flex h-16 items-center justify-between gap-2 border-b border-border bg-bg px-4">
          <span className="text-lg font-bold">{messages.store.name}</span>
          <Button
            variant="ghost"
            onClick={() => {
              void session.signOut();
            }}
          >
            <LogOut aria-hidden="true" className="size-5" />
            {messages.shell.signOut}
          </Button>
        </header>
        <main id="isi" className="mx-auto w-full max-w-xl p-4 md:p-6">
          {onChangePage ? children : <Pending />}
        </main>
      </div>
    );
  }

  return (
    <Chrome items={visibleNav(NAV, session.permissions)} pathname={pathname}>
      {children}
    </Chrome>
  );
}
