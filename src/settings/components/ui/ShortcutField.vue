<script setup lang="ts">
import { ref } from "vue";
import { X } from "lucide-vue-next";
import { shortcutFromEvent } from "../../shortcuts";
import KeyCaps from "./KeyCaps.vue";

defineProps<{
  shortcut: string;
  label: string;
}>();

const emit = defineEmits<{
  (e: "change", shortcut: string): void;
}>();

const recording = ref(false);

function onKeydown(event: KeyboardEvent) {
  if (!recording.value) return;
  event.preventDefault();
  event.stopPropagation();

  if (event.key === "Escape") {
    recording.value = false;
    return;
  }

  const shortcut = shortcutFromEvent(event);
  if (shortcut) {
    recording.value = false;
    emit("change", shortcut);
  }
}
</script>

<template>
  <span class="flex w-full items-center gap-1">
    <button
      type="button"
      class="field flex items-center justify-center"
      :class="{ 'border-accent!': recording }"
      :aria-label="`Change ${label}`"
      title="Click, then press the new shortcut"
      @click="recording = !recording"
      @keydown="onKeydown"
      @blur="recording = false"
    >
      <span v-if="recording" class="text-accent">Press keys (Esc to cancel)</span>
      <KeyCaps v-else-if="shortcut" :shortcut="shortcut" />
      <span v-else class="text-faint">Not set</span>
    </button>
    <button
      type="button"
      class="rounded-md p-1.5 text-faint transition hover:text-ink"
      :class="{ invisible: !shortcut || recording }"
      :aria-label="`Clear ${label}`"
      title="Clear shortcut"
      @click="emit('change', '')"
    >
      <X class="h-3.5 w-3.5" />
    </button>
  </span>
</template>
