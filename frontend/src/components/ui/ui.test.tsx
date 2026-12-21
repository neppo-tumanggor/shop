import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { checkA11y, renderWithProviders } from "@/test/render";

import {
  AlertDialog,
  Badge,
  Button,
  Checkbox,
  Dialog,
  Drawer,
  EmptyState,
  ErrorState,
  Input,
  Menu,
  Select,
  Skeleton,
  Spinner,
  StickyActionBar,
  Switch,
  Tabs,
  Textarea,
  Tooltip,
  useToast,
  type ButtonVariant,
} from "./index";

const variants: ButtonVariant[] = ["primary", "secondary", "outline", "ghost", "danger"];

describe("Button", () => {
  it("renders_every_variant_without_axe_violations", async () => {
    render(
      <div>
        {variants.map((v) => (
          <Button key={v} variant={v}>
            {v}
          </Button>
        ))}
        <Button size="sm">kecil</Button>
        <Button loading>memuat</Button>
        <Button disabled>mati</Button>
      </div>,
    );
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("has_a_44px_touch_target_class", () => {
    render(<Button>Aksi</Button>);
    expect(screen.getByRole("button", { name: "Aksi" }).className).toMatch(/min-h-11/);
    expect(screen.getByRole("button", { name: "Aksi" }).className).toMatch(/min-w-11/);
  });

  it("ignores_every_click_while_loading_and_announces_status", async () => {
    const onClick = vi.fn();
    render(
      <Button loading onClick={onClick}>
        Simpan
      </Button>,
    );
    const button = screen.getByRole("button", { name: /Simpan/ });
    expect(button).toHaveAttribute("aria-busy", "true");
    expect(screen.getByRole("status")).toHaveTextContent("Sedang memproses");
    const user = userEvent.setup();
    await user.click(button);
    await user.click(button);
    await user.keyboard("{Enter}");
    expect(onClick).not.toHaveBeenCalled();
  });

  it("does_not_submit_a_form_while_loading", async () => {
    const onSubmit = vi.fn((e: { preventDefault: () => void }) => {
      e.preventDefault();
    });
    render(
      <form onSubmit={onSubmit}>
        <Button type="submit" loading>
          Kirim
        </Button>
      </form>,
    );
    await userEvent.setup().click(screen.getByRole("button"));
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("clicks_normally_when_not_loading", async () => {
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Ya</Button>);
    await userEvent.setup().click(screen.getByRole("button", { name: "Ya" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});

describe("Input dan Textarea (P13)", () => {
  it("links_label_description_and_error_with_aria", async () => {
    render(
      <div>
        <Input name="email" label="Email" description="Pakai email kerja" error="Format salah" />
        <Textarea name="catatan" label="Catatan" />
      </div>,
    );
    const input = screen.getByLabelText("Email");
    expect(input).toHaveAttribute("aria-invalid", "true");
    const ids = (input.getAttribute("aria-describedby") ?? "").split(" ");
    const texts = ids.map((id) => document.getElementById(id)?.textContent);
    expect(texts).toContain("Format salah");
    expect(texts).toContain("Pakai email kerja");
    expect(screen.getByLabelText("Catatan")).not.toHaveAttribute("aria-invalid", "true");
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("is_focusable_by_tab", async () => {
    render(<Input name="x" label="Nama" />);
    await userEvent.setup().tab();
    expect(screen.getByLabelText("Nama")).toHaveFocus();
  });
});

describe("Checkbox, Switch, Select", () => {
  it("toggle_with_keyboard_and_have_names", async () => {
    const user = userEvent.setup();
    const onCheck = vi.fn();
    const onSwitch = vi.fn();
    render(
      <div>
        <Checkbox label="Setuju" onCheckedChange={onCheck} />
        <Switch label="Aktif" onCheckedChange={onSwitch} />
      </div>,
    );
    await user.tab();
    await user.keyboard(" ");
    expect(onCheck).toHaveBeenCalledWith(true);
    await user.tab();
    await user.keyboard(" ");
    expect(onSwitch).toHaveBeenCalledWith(true);
    expect(screen.getByRole("checkbox", { name: "Setuju" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Aktif" })).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("select_opens_and_chooses_an_option", async () => {
    const user = userEvent.setup();
    const onValueChange = vi.fn();
    render(
      <Select
        label="Provinsi"
        placeholder="Pilih"
        options={[
          { label: "Jawa Barat", value: "jb" },
          { label: "Bali", value: "bl" },
        ]}
        onValueChange={onValueChange}
      />,
    );
    const trigger = screen.getByRole("combobox", { name: /Provinsi/ });
    await user.click(trigger);
    await user.click(await screen.findByRole("option", { name: "Bali" }));
    expect(onValueChange).toHaveBeenCalledWith("bl");
  });
});

describe("Dialog, AlertDialog, Drawer", () => {
  it("dialog_traps_focus_closes_on_escape_and_returns_focus", async () => {
    const user = userEvent.setup();
    render(
      <Dialog title="Judul" description="Keterangan" trigger={<Button>Buka</Button>}>
        <Button>Isi</Button>
      </Dialog>,
    );
    const trigger = screen.getByRole("button", { name: "Buka" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Judul" });
    expect(within(dialog).getByText("Keterangan")).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(trigger).toHaveFocus();
  });

  it("alert_dialog_confirms_and_cancels", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(
      <AlertDialog
        title="Hapus?"
        description="Tidak bisa dibatalkan"
        confirmLabel="Hapus"
        onConfirm={onConfirm}
        trigger={<Button variant="danger">Hapus produk</Button>}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Hapus produk" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Hapus?" });
    await user.click(within(dialog).getByRole("button", { name: "Batal" }));
    expect(onConfirm).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Hapus produk" }));
    await user.click(await screen.findByRole("button", { name: "Hapus" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("drawer_has_an_accessible_name_for_every_side", async () => {
    for (const side of ["left", "right", "bottom"] as const) {
      const { unmount } = render(
        <Drawer open side={side} title={`Laci ${side}`}>
          isi
        </Drawer>,
      );
      expect(await screen.findByRole("dialog", { name: `Laci ${side}` })).toBeInTheDocument();
      expect(await checkA11y()).toHaveNoViolations();
      unmount();
    }
  });
});

describe("Menu, Tooltip, Tabs", () => {
  it("menu_opens_with_keyboard_and_runs_an_action", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(
      <Menu
        trigger={<Button aria-label="Menu pengguna">U</Button>}
        entries={[
          { label: "Keluar", onSelect },
          { type: "separator" },
          { type: "link", label: "Bantuan", href: "/bantuan" },
        ]}
      />,
    );
    await user.tab();
    await user.keyboard("{Enter}");
    await user.click(await screen.findByRole("menuitem", { name: "Keluar" }));
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("tooltip_shows_on_focus", async () => {
    const user = userEvent.setup();
    render(
      <Tooltip content="Petunjuk">
        <Button>Tombol</Button>
      </Tooltip>,
    );
    await user.tab();
    expect(await screen.findByText("Petunjuk")).toBeInTheDocument();
  });

  it("tabs_switch_with_arrow_keys_and_pass_axe", async () => {
    const user = userEvent.setup();
    render(
      <Tabs
        label="Detail"
        tabs={[
          { value: "a", label: "Satu", content: "isi satu" },
          { value: "b", label: "Dua", content: "isi dua" },
        ]}
      />,
    );
    expect(screen.getByText("isi satu")).toBeVisible();
    await user.tab();
    await user.keyboard("{ArrowRight}{Enter}");
    expect(await screen.findByText("isi dua")).toBeVisible();
    expect(await checkA11y()).toHaveNoViolations();
  });
});

describe("Toast", () => {
  function Trigger() {
    const toast = useToast();
    return (
      <Button
        onClick={() => {
          toast.show({ message: "Tersimpan", action: { label: "Urungkan", onClick: vi.fn() } });
        }}
      >
        Simpan
      </Button>
    );
  }

  it("shows_a_message_with_an_undo_action", async () => {
    renderWithProviders(<Trigger />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Simpan" }));
    expect(await screen.findByText("Tersimpan")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Urungkan" })).toBeInTheDocument();
  });

  it("throws_outside_the_provider", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    expect(() => render(<Trigger />)).toThrow(/ToastProvider/);
    spy.mockRestore();
  });
});

describe("Badge, Skeleton, EmptyState, ErrorState, Spinner, StickyActionBar", () => {
  it("badge_always_shows_text_besides_color_for_every_tone", async () => {
    render(
      <div>
        <Badge>Netral</Badge>
        <Badge tone="success">Dibayar</Badge>
        <Badge tone="warning">Menunggu</Badge>
        <Badge tone="danger">Dibatalkan</Badge>
      </div>,
    );
    for (const text of ["Netral", "Dibayar", "Menunggu", "Dibatalkan"])
      expect(screen.getByText(text)).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("skeleton_and_spinner_are_hidden_from_assistive_tech", () => {
    const { container } = render(
      <div>
        <Skeleton className="h-4 w-4" />
        <Spinner />
      </div>,
    );
    for (const el of container.querySelectorAll("[aria-hidden]"))
      expect(el).toHaveAttribute("aria-hidden", "true");
    expect(container.querySelectorAll("[aria-hidden='true']")).toHaveLength(2);
  });

  it("empty_state_has_title_description_and_action", async () => {
    render(
      <EmptyState
        title="Belum ada produk"
        description="Tambahkan produk pertama"
        action={<Button>Tambah produk</Button>}
      />,
    );
    expect(screen.getByRole("heading", { name: "Belum ada produk" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tambah produk" })).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("error_state_shows_the_problem_message_and_retries", async () => {
    const onRetry = vi.fn();
    render(
      <ErrorState
        problem={{ status: 500, code: "X", message: "Server sibuk", fields: [] }}
        onRetry={onRetry}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Server sibuk");
    await userEvent.setup().click(screen.getByRole("button", { name: "Coba lagi" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("error_state_never_prints_a_stack_trace", () => {
    render(<ErrorState />);
    expect(screen.getByRole("alert").textContent).not.toMatch(/at .*\(|Error:/);
  });

  it("sticky_action_bar_renders_children", () => {
    render(
      <StickyActionBar>
        <Button>Beli</Button>
      </StickyActionBar>,
    );
    expect(screen.getByRole("button", { name: "Beli" })).toBeInTheDocument();
  });
});

describe("act helper sanity", () => {
  it("does_not_leave_pending_updates", async () => {
    await act(async () => {
      await Promise.resolve();
    });
  });
});
