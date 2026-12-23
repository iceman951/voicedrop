<script setup lang="ts">
const props = defineProps<{
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
}>();

const emit = defineEmits<{
  (e: "change", value: number): void;
}>();

// Applied when the user is done typing, so a half-typed number is not corrected under the cursor.
function onChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const typed = input.valueAsNumber;
  const next = Number.isNaN(typed)
    ? props.value
    : Math.round(Math.min(props.max, Math.max(props.min, typed)));
  input.value = String(next);
  if (next !== props.value) emit("change", next);
}
</script>

<template>
  <span class="relative block w-full">
    <input
      type="number"
      class="field pr-9! tabular-nums [&::-webkit-inner-spin-button]:appearance-none"
      :min="min"
      :max="max"
      :step="step ?? 1"
      :value="value"
      @change="onChange"
    />
    <span class="pointer-events-none absolute inset-y-0 right-3 flex items-center text-xs text-faint">
      {{ unit }}
    </span>
  </span>
</template>
