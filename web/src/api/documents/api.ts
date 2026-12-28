//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
//
// Document library API client (Pro): e-invoice extraction + user-curated
// document entries (one entry = one file content in one account).
import axiosInstance from '@/api/axiosInstance'

export interface DocumentType {
  id: number
  account_id: number
  slug: string
  name: string
  builtin: boolean
  sort_order: number
  document_count?: number
}

export interface DocumentTag {
  id: number
  name: string
  color?: string | null
  document_count?: number
}

export interface DocumentCorrespondent {
  id: number
  name: string
  vat_id?: string | null
  document_count?: number
}

export interface InvoiceFields {
  document_type?: string | null
  subtype?: string | null
  profile?: string | null
  document_number?: string | null
  counterparty_name?: string | null
  counterparty_vat?: string | null
  buyer_name?: string | null
  buyer_vat?: string | null
  country_code?: string | null
  document_date?: string | null
  due_date?: string | null
  currency?: string | null
  amount_net_minor?: number | null
  amount_tax_minor?: number | null
  amount_gross_minor?: number | null
  line_count?: number | null
  core_key?: string | null
  field_fingerprint?: string | null
  payload?: {
    lines?: Array<{
      id?: string
      description?: string | null
      quantity?: string | null
      unit?: string | null
      net_amount?: string | null
    }>
    warnings?: string[]
    extra?: Record<string, string>
    [key: string]: unknown
  }
}

export interface DocumentEntry {
  account_id: number
  content_hash: string
  storage_hash: string
  origin: 'auto' | 'manual'
  type_id?: number | null
  title?: string | null
  correspondent_id?: number | null
  document_date?: string | null
  status: 'pending' | 'processed' | 'ignored'
  note?: string | null
  hidden: boolean
  added_by?: number | null
  added_at: number
  updated_by?: number | null
  updated_at: number
  tags: DocumentTag[]
  invoice?: InvoiceFields | null
  effective?: {
    type?: DocumentType | null
    title?: string | null
    correspondent_id?: number | null
    correspondent_name?: string | null
    /** Effective counterparty VAT: the linked correspondent's VAT, or the
     *  parsed invoice value when no correspondent is linked. */
    correspondent_vat?: string | null
    document_date?: string | null
  }
  occurrences?: DocumentOccurrence[]
}

export interface DocumentOccurrence {
  account_id: number
  envelope_id: string
  attachment_id: string
  mailbox_id: number
  subject: string
  from: string
  date: number
  ingest_at: number
  filename?: string | null
  ext?: string | null
  content_type: string
  size: number
  content_hash: string
  storage_hash?: string | null
}

export type DocumentSortDirection = 'asc' | 'desc'

export interface DocumentListParams {
  account_id?: number
  type_id?: number
  tag_id?: number
  /** Effective correspondent id; 0 means "no correspondent assigned". */
  correspondent_id?: number
  status?: string
  q?: string
  /** Inclusive document-date bounds as YYYY-MM-DD. */
  date_from?: string
  date_to?: string
  include_hidden?: boolean
  sort_by?: string
  sort_dir?: DocumentSortDirection
  page?: number
  page_size?: number
}

export interface DocumentListResponse {
  items: DocumentEntry[]
  total_items: number
  page: number
  page_size: number
}

export async function list_documents(
  params: DocumentListParams
): Promise<DocumentListResponse> {
  const { data } = await axiosInstance.get<DocumentListResponse>(
    'api/v1/documents',
    { params }
  )
  return data
}

export async function get_document(
  accountId: number,
  contentHash: string
): Promise<DocumentEntry> {
  const { data } = await axiosInstance.get<DocumentEntry>(
    `api/v1/documents/${accountId}/${encodeURIComponent(contentHash)}`
  )
  return data
}

export interface AddDocumentRequest {
  account_id: number
  content_hash: string
  storage_hash?: string
  type_id?: number | null
  title?: string | null
  correspondent_id?: number | null
  document_date?: string | null
  tag_ids?: number[]
}

export async function add_document(
  req: AddDocumentRequest
): Promise<DocumentEntry> {
  const { data } = await axiosInstance.post<DocumentEntry>(
    'api/v1/documents',
    req
  )
  return data
}

export interface UpdateDocumentRequest {
  type_id?: number | null
  title?: string | null
  correspondent_id?: number | null
  document_date?: string | null
  status?: DocumentEntry['status']
  note?: string | null
  hidden?: boolean
}

export async function update_document(
  accountId: number,
  contentHash: string,
  patch: UpdateDocumentRequest
): Promise<DocumentEntry> {
  const { data } = await axiosInstance.patch<DocumentEntry>(
    `api/v1/documents/${accountId}/${encodeURIComponent(contentHash)}`,
    patch
  )
  return data
}

export async function add_document_tag(
  accountId: number,
  contentHash: string,
  tagId: number
): Promise<void> {
  await axiosInstance.post(
    `api/v1/documents/${accountId}/${encodeURIComponent(contentHash)}/tags`,
    { tag_id: tagId }
  )
}

export async function remove_document_tag(
  accountId: number,
  contentHash: string,
  tagId: number
): Promise<void> {
  await axiosInstance.delete(
    `api/v1/documents/${accountId}/${encodeURIComponent(contentHash)}/tags/${tagId}`
  )
}

export async function list_document_types(
  accountId: number
): Promise<DocumentType[]> {
  const { data } = await axiosInstance.get<{ items: DocumentType[] }>(
    'api/v1/documents/types',
    { params: { account_id: accountId } }
  )
  return data.items ?? []
}

export interface DocumentCorrespondentPage {
  items: DocumentCorrespondent[]
  total_items: number
  page: number
  page_size: number
}

export async function list_correspondents_page(
  accountId: number,
  params?: { q?: string; page?: number; page_size?: number }
): Promise<DocumentCorrespondentPage> {
  const { data } = await axiosInstance.get<DocumentCorrespondentPage>(
    'api/v1/documents/correspondents',
    {
      params: {
        account_id: accountId,
        q: params?.q || undefined,
        page: params?.page,
        page_size: params?.page_size,
      },
    }
  )
  return {
    items: data?.items ?? [],
    total_items: data?.total_items ?? 0,
    page: data?.page ?? params?.page ?? 1,
    page_size: data?.page_size ?? params?.page_size ?? 0,
  }
}

export async function create_document_type(
  accountId: number,
  slug: string,
  name: string
): Promise<DocumentType> {
  const { data } = await axiosInstance.post<DocumentType>(
    'api/v1/documents/types',
    { account_id: accountId, slug, name }
  )
  return data
}

export async function list_document_tags(
  accountId: number
): Promise<DocumentTag[]> {
  const { data } = await axiosInstance.get<{ items: DocumentTag[] }>(
    'api/v1/documents/tags',
    { params: { account_id: accountId } }
  )
  return data.items ?? []
}

export interface DocumentLibraryMeta {
  builtin_types: DocumentType[]
  types: Record<string, DocumentType[]>
  tags: Record<string, DocumentTag[]>
  correspondents: Record<string, DocumentCorrespondent[]>
}

/**
 * Batch document types + tags for many accounts in one request. Omit
 * `accountIds` to cover every account in the caller's scope.
 */
export async function list_documents_meta(
  accountIds?: number[]
): Promise<DocumentLibraryMeta> {
  const { data } = await axiosInstance.post<DocumentLibraryMeta>(
    'api/v1/documents/meta',
    accountIds && accountIds.length > 0 ? { account_ids: accountIds } : {}
  )
  return {
    builtin_types: data?.builtin_types ?? [],
    types: data?.types ?? {},
    tags: data?.tags ?? {},
    correspondents: data?.correspondents ?? {},
  }
}

export async function create_document_tag(
  accountId: number,
  name: string,
  color?: string
): Promise<DocumentTag> {
  const { data } = await axiosInstance.post<DocumentTag>(
    'api/v1/documents/tags',
    { account_id: accountId, name, color }
  )
  return data
}

export async function list_correspondents(
  accountId: number
): Promise<DocumentCorrespondent[]> {
  const { data } = await axiosInstance.get<{
    items: DocumentCorrespondent[]
  }>('api/v1/documents/correspondents', { params: { account_id: accountId } })
  return data.items ?? []
}

export async function create_correspondent(
  accountId: number,
  name: string,
  vatId?: string
): Promise<DocumentCorrespondent> {
  const { data } = await axiosInstance.post<DocumentCorrespondent>(
    'api/v1/documents/correspondents',
    { account_id: accountId, name, vat_id: vatId }
  )
  return data
}

export async function update_correspondent(
  id: number,
  patch: { name?: string; vat_id?: string | null }
): Promise<DocumentCorrespondent> {
  const { data } = await axiosInstance.patch<DocumentCorrespondent>(
    `api/v1/documents/correspondents/${id}/edit`,
    patch
  )
  return data
}

export async function delete_correspondent(id: number): Promise<void> {
  await axiosInstance.delete(`api/v1/documents/correspondents/${id}`)
}

export async function merge_correspondent(
  id: number,
  targetId: number
): Promise<{ merged_documents: number }> {
  const { data } = await axiosInstance.post<{ merged_documents: number }>(
    `api/v1/documents/correspondents/${id}/merge`,
    { target_id: targetId }
  )
  return data
}

export async function update_document_type(
  id: number,
  name: string
): Promise<DocumentType> {
  const { data } = await axiosInstance.patch<DocumentType>(
    `api/v1/documents/types/${id}/edit`,
    { name }
  )
  return data
}

export async function delete_document_type(id: number): Promise<void> {
  await axiosInstance.delete(`api/v1/documents/types/${id}`)
}

export async function update_document_tag(
  id: number,
  patch: { name?: string; color?: string | null }
): Promise<DocumentTag> {
  const { data } = await axiosInstance.patch<DocumentTag>(
    `api/v1/documents/tags/${id}/edit`,
    patch
  )
  return data
}

export async function delete_document_tag(id: number): Promise<void> {
  await axiosInstance.delete(`api/v1/documents/tags/${id}`)
}

export async function export_documents(
  params: DocumentListParams
): Promise<{ blob: Blob; filename: string }> {
  const response = await axiosInstance.post(
    'api/v1/documents/export',
    {
      account_id: params.account_id,
      type_id: params.type_id,
      tag_id: params.tag_id,
      correspondent_id: params.correspondent_id,
      status: params.status,
      q: params.q,
      date_from: params.date_from,
      date_to: params.date_to,
      sort_by: params.sort_by,
      sort_dir: params.sort_dir,
    },
    { responseType: 'blob' }
  )
  const disposition = response.headers?.['content-disposition'] as
    | string
    | undefined
  let filename = 'bichon-documents.zip'
  if (disposition) {
    const match = /filename="?([^";]+)"?/i.exec(disposition)
    if (match?.[1]) filename = match[1]
  }
  return { blob: response.data as Blob, filename }
}

export interface DocumentBatchEntry {
  account_id: number
  content_hash: string
}

export interface DocumentBatchSet {
  /** `null` clears the user override. */
  type_id?: number | null
  /** `null` clears the user override. */
  correspondent_id?: number | null
  status?: 'pending' | 'processed' | 'ignored'
  hidden?: boolean
}

export interface DocumentBatchRequest {
  entries: DocumentBatchEntry[]
  set?: DocumentBatchSet
  add_tags?: number[]
  remove_tags?: number[]
}

export interface DocumentBatchResult {
  updated: number
  failed: Array<{
    account_id: number
    content_hash: string
    error: string
  }>
}

/** Apply metadata and/or tag changes to many entries in one request. */
export async function batch_update_documents(
  payload: DocumentBatchRequest
): Promise<DocumentBatchResult> {
  const { data } = await axiosInstance.post<DocumentBatchResult>(
    'api/v1/documents/batch',
    payload
  )
  return {
    updated: data?.updated ?? 0,
    failed: data?.failed ?? [],
  }
}

export interface DocumentsSettings {
  enabled: boolean
}

/** Pro/Enterprise/Desktop: site-wide document library switch. */
export async function get_documents_settings(): Promise<DocumentsSettings> {
  const { data } = await axiosInstance.get<DocumentsSettings>(
    'api/v1/documents/settings'
  )
  return data
}

export async function update_documents_settings(
  enabled: boolean
): Promise<DocumentsSettings> {
  const { data } = await axiosInstance.put<DocumentsSettings>(
    'api/v1/documents/settings',
    { enabled }
  )
  return data
}
