"use client";

import { ChevronDown, KeyRound, LogOut, UserRound } from "lucide-react";
import { useRouter } from "next/navigation";

import { Button, Menu } from "@/components/ui";
import { messages } from "@/lib/messages";
import { CHANGE_PASSWORD_PATH, useAdminSession } from "@/lib/session";

/** Menu pengguna: nama, peran, Ganti kata sandi, dan Keluar (R9.3). */
export function UserMenu({ hideChangePassword = false }: { hideChangePassword?: boolean }) {
  const session = useAdminSession();
  const router = useRouter();
  if (session.status !== "ready") return null;
  const { principal } = session;
  const role = messages.shell.roles[principal.role] ?? principal.role;
  return (
    <Menu
      trigger={
        <Button variant="ghost">
          <UserRound aria-hidden="true" className="size-5" />
          <span className="sr-only">{messages.shell.userMenu}: </span>
          <span className="sr-only text-left leading-tight sm:not-sr-only">
            <span className="block text-sm font-semibold text-text">{principal.name}</span>
            <span className="block text-xs font-normal text-text-muted">{role}</span>
          </span>
          <ChevronDown aria-hidden="true" className="size-4" />
        </Button>
      }
      entries={[
        ...(hideChangePassword
          ? []
          : [
              {
                label: messages.shell.changePassword,
                icon: <KeyRound aria-hidden="true" className="size-4" />,
                onSelect: () => {
                  router.push(CHANGE_PASSWORD_PATH);
                },
              } as const,
            ]),
        {
          label: messages.shell.signOut,
          icon: <LogOut aria-hidden="true" className="size-4" />,
          onSelect: () => {
            void session.signOut();
          },
        },
      ]}
    />
  );
}
