import { onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listLocalModels, onLocalModelsChanged } from "../api";
import type { LocalModelStatus } from "../types";

/** On-device models and whether they are downloaded, kept in sync with the backend. */
export function useLocalModels() {
  const models = ref<LocalModelStatus[]>([]);
  let unlisten: UnlistenFn | undefined;
  let unmounted = false;

  async function refresh() {
    try {
      models.value = await listLocalModels();
    } catch (err) {
      console.error("Failed to list on-device models:", err);
    }
  }

  onMounted(async () => {
    await refresh();
    const stop = await onLocalModelsChanged(refresh);
    if (unmounted) stop();
    else unlisten = stop;
  });

  onUnmounted(() => {
    unmounted = true;
    unlisten?.();
  });

  return { models };
}
