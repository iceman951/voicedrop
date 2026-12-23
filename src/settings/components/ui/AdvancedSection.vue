<script setup lang="ts">
import { ChevronRight } from "lucide-vue-next";
</script>

<template>
  <details class="group">
    <summary
      class="inline-flex list-none items-center gap-1 rounded-md text-[13px] text-muted transition hover:text-ink [&::-webkit-details-marker]:hidden"
    >
      <ChevronRight class="h-4 w-4 transition-transform group-open:rotate-90" />
      Advanced
    </summary>
    <slot />
  </details>
</template>
