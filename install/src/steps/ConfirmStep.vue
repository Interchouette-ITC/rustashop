<script setup>
import InstallShell from '../components/InstallShell.vue';

defineProps({
  wipeRequired: { type: Boolean, default: false },
  wipeConfirmed: { type: Boolean, default: false },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' },
});

defineEmits(['update:wipeConfirmed', 'back', 'finish']);
</script>

<template>
  <InstallShell title="Write secrets">
    <label v-if="wipeRequired" class="check">
      <input
        type="checkbox"
        :checked="wipeConfirmed"
        @change="$emit('update:wipeConfirmed', $event.target.checked)"
      />
      I understand this will wipe my shop files and database.
    </label>
    <p v-if="!wipeRequired" class="muted">First-time install: no wipe confirmation needed.</p>
    <p v-if="error" class="err">{{ error }}</p>
    <template #actions>
      <button type="button" class="secondary" :disabled="busy" @click="$emit('back')">Back</button>
      <button type="button" :disabled="busy" @click="$emit('finish')">
        {{ busy ? 'Working…' : 'Finish install' }}
      </button>
    </template>
  </InstallShell>
</template>
