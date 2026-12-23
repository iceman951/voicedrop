<script setup lang="ts">
defineProps<{
  checked: boolean;
}>();

const emit = defineEmits<{
  (e: "change", checked: boolean): void;
}>();
</script>

<template>
  <input
    type="checkbox"
    role="switch"
    class="relative h-5 w-9 cursor-pointer appearance-none rounded-full bg-[#949494] transition-colors before:absolute before:left-0.5 before:top-0.5 before:h-4 before:w-4 before:rounded-full before:bg-canvas before:transition-transform checked:bg-accent checked:before:translate-x-4"
    :checked="checked"
    @change="emit('change', ($event.target as HTMLInputElement).checked)"
  />
</template>
