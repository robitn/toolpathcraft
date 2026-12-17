<script setup lang="ts">
// One labelled number box (ported from the mockup's NumField.vue). An empty box emits NaN, and the
// editor reports it as a field that is not a number.
defineProps<{
  label: string;
  unit?: string;
  modelValue: number | null | undefined;
  step?: number;
  min?: number;
  disabled?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [value: number] }>();

function onInput(e: Event) {
  const v = (e.target as HTMLInputElement).value;
  emit("update:modelValue", v === "" ? NaN : Number(v));
}
</script>

<template>
  <label class="field" :class="{ dis: disabled }">
    <span class="lbl">{{ label }}</span>
    <input
      type="number"
      :step="step ?? 0.1"
      :min="min"
      :disabled="disabled"
      :value="typeof modelValue === 'number' && Number.isFinite(modelValue) ? modelValue : ''"
      @input="onInput"
    />
    <span class="unit">{{ unit ?? "" }}</span>
  </label>
</template>
