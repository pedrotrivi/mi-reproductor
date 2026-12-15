import { create } from "zustand";
import {
  deleteDebridCloudItem,
  listDebridDownloads,
  type DebridDownloadItem,
} from "../services/debridCloud";

interface DebridCloudState {
  open: boolean;
  items: DebridDownloadItem[];
  loading: boolean;
  error: string | null;
  /** Elemento del que se está resolviendo/borrando una acción. */
  busyId: string | null;
  setOpen: (open: boolean) => void;
  refresh: () => Promise<void>;
  remove: (item: DebridDownloadItem) => Promise<void>;
}

export const useDebridCloudStore = create<DebridCloudState>((set, get) => ({
  open: false,
  items: [],
  loading: false,
  error: null,
  busyId: null,
  setOpen: (open) => set({ open }),
  refresh: async () => {
    if (get().loading) return;
    set({ loading: true });
    try {
      const report = await listDebridDownloads();
      set({
        items: report.items,
        error: report.warnings.length ? report.warnings.join(" · ") : null,
      });
    } catch (err) {
      set({ error: err instanceof Error ? err.message : String(err) });
    } finally {
      set({ loading: false });
    }
  },
  remove: async (item) => {
    set({ busyId: item.id });
    try {
      await deleteDebridCloudItem(item.provider, item.kind, item.id);
      set({
        items: get().items.filter(
          (entry) => !(entry.id === item.id && entry.provider === item.provider),
        ),
        error: null,
      });
    } catch (err) {
      set({ error: err instanceof Error ? err.message : String(err) });
    } finally {
      set({ busyId: null });
    }
  },
}));

export const openDebridCloud = (): void => {
  useDebridCloudStore.getState().setOpen(true);
};
