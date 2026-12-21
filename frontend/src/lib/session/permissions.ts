/** Benar tepat ketika `permission` ada pada daftar izin dari `GET /admin/me`. */
export function hasPermission(permissions: ReadonlySet<string>, permission: string): boolean {
  return permissions.has(permission);
}
