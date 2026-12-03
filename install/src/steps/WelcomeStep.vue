<script setup>
import InstallShell from '../components/InstallShell.vue';

defineProps({
  wipeRequired: { type: Boolean, default: false },
  statusLoaded: { type: Boolean, default: false },
});

defineEmits(['next']);
</script>

<template>
  <InstallShell title="rustashop install">
    <p>
      Configures Postgres (<code>DATABASE_URL</code>) and creates an opaque admin API path plus
      bearer token in <code>.env</code>.
    </p>
    <p v-if="statusLoaded">
      Wipe required: <strong>{{ wipeRequired ? 'yes' : 'no' }}</strong>
    </p>
    <template #actions>
      <button type="button" @click="$emit('next')">Continue</button>
    </template>
  </InstallShell>
</template>
