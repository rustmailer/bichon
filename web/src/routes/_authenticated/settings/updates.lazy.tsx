import { createLazyFileRoute } from '@tanstack/react-router'
import { UpdateChecksSettings } from '@/features/settings/updates'

export const Route = createLazyFileRoute('/_authenticated/settings/updates')({
  component: UpdateChecksSettings,
})
