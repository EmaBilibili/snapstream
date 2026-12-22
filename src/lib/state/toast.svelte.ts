export type ToastKind = "info" | "success" | "warning" | "error";

export interface ToastEntry {
  id: string;
  message: string;
  kind: ToastKind;
}

class ToastStore {
  items = $state<ToastEntry[]>([]);
  private timers = new Map<string, ReturnType<typeof setTimeout>>();

  show(message: string, kind: ToastKind = "info", durationMs = 3800): string {
    const id = `toast_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    const next: ToastEntry = { id, message, kind };
    // Keep at most 4 stacked toasts
    const existing = this.items.slice(-3);
    this.items = [...existing, next];

    const timer = setTimeout(() => {
      this.dismiss(id);
    }, durationMs);
    this.timers.set(id, timer);
    return id;
  }

  info(message: string, durationMs?: number): string {
    return this.show(message, "info", durationMs);
  }

  success(message: string, durationMs?: number): string {
    return this.show(message, "success", durationMs);
  }

  warning(message: string, durationMs?: number): string {
    return this.show(message, "warning", durationMs);
  }

  error(message: string, durationMs?: number): string {
    return this.show(message, "error", durationMs ?? 4800);
  }

  dismiss(id: string): void {
    const timer = this.timers.get(id);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.timers.delete(id);
    }
    this.items = this.items.filter((t) => t.id !== id);
  }

  clear(): void {
    for (const timer of this.timers.values()) {
      clearTimeout(timer);
    }
    this.timers.clear();
    this.items = [];
  }

  destroy(): void {
    this.clear();
  }
}

export const toast = new ToastStore();
