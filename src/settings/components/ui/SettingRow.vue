<script setup lang="ts">
withDefaults(
  defineProps<{
    title: string;
    hint?: string;
    /** A row with one form control is a label, so that clicking its text reaches the control. */
    as?: "label" | "div";
  }>(),
  { hint: undefined, as: "label" },
);
</script>

<template>
  <component :is="as" class="flex min-h-15 items-center justify-between gap-6 py-3">
    <span class="min-w-0">
      <span class="block text-[13px]">{{ title }}</span>
      <span v-if="hint" class="mt-0.5 block text-xs leading-relaxed text-faint">{{ hint }}</span>
    </span>
    <span class="flex shrink-0 justify-end"><slot /></span>
  </component>
</template>
