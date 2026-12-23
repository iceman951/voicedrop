<script setup lang="ts">
import { computed } from "vue";
import { shortcutKeys } from "../../shortcuts";

const props = defineProps<{
  shortcut: string;
}>();

const keys = computed(() => shortcutKeys(props.shortcut));
</script>

<template>
  <span class="inline-flex items-center gap-1">
    <kbd
      v-for="key in keys"
      :key="key"
      class="inline-flex h-5 min-w-5 items-center justify-center rounded bg-raised px-1.5 font-sans text-[11px] font-medium text-ink"
    >
      {{ key }}
    </kbd>
  </span>
</template>
