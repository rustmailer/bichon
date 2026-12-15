import { createLazyFileRoute } from '@tanstack/react-router'
import { McpSettings } from '@/features/settings/mcp'

export const Route = createLazyFileRoute('/_authenticated/settings/mcp')({
  component: McpSettings,
})
