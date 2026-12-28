import { createLazyFileRoute } from '@tanstack/react-router'
import { DocumentsSettings } from '@/features/settings/documents'

export const Route = createLazyFileRoute('/_authenticated/settings/documents')({
  component: DocumentsSettings,
})
