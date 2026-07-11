// PDF export for the Documentation page — jsPDF + autotable, styled to match
// the MRDCP identity (indigo accent band, clean sans layout, footer page nums).
import { jsPDF } from 'jspdf'
import autoTable from 'jspdf-autotable'

const ACCENT: [number, number, number] = [91, 103, 242]
const TEXT: [number, number, number] = [45, 51, 80]
const MUTED: [number, number, number] = [124, 132, 160]

const M = 48 // page margin (pt)

export type PdfSection = {
  title: string
  body?: string
  bullets?: string[]
  table?: { head: string[]; rows: string[][] }
  code?: string
}

export function downloadPdf(filename: string, docTitle: string, subtitle: string, sections: PdfSection[]) {
  const pdf = new jsPDF({ unit: 'pt', format: 'a4' })
  const pageW = pdf.internal.pageSize.getWidth()
  const pageH = pdf.internal.pageSize.getHeight()
  let y = 0

  // ---- cover band ----
  pdf.setFillColor(...ACCENT)
  pdf.rect(0, 0, pageW, 110, 'F')
  pdf.setTextColor(255, 255, 255)
  pdf.setFont('helvetica', 'bold')
  pdf.setFontSize(21)
  pdf.text(docTitle, M, 58)
  pdf.setFont('helvetica', 'normal')
  pdf.setFontSize(10.5)
  pdf.text(subtitle, M, 80)
  pdf.setFontSize(8.5)
  pdf.text(`Generated ${new Date().toISOString().slice(0, 19).replace('T', ' ')} UTC`, M, 96)
  y = 140

  const ensure = (needed: number) => {
    if (y + needed > pageH - 60) {
      pdf.addPage()
      y = 64
    }
  }

  for (const s of sections) {
    ensure(48)
    // section heading with accent underline
    pdf.setTextColor(...ACCENT)
    pdf.setFont('helvetica', 'bold')
    pdf.setFontSize(13)
    pdf.text(s.title, M, y)
    pdf.setDrawColor(...ACCENT)
    pdf.setLineWidth(1.4)
    pdf.line(M, y + 5, M + Math.min(pdf.getTextWidth(s.title), pageW - 2 * M), y + 5)
    y += 22

    if (s.body) {
      pdf.setTextColor(...TEXT)
      pdf.setFont('helvetica', 'normal')
      pdf.setFontSize(9.5)
      const clean = s.body.replace(/`/g, '').replace(/\*\*/g, '')
      const lines = pdf.splitTextToSize(clean, pageW - 2 * M)
      for (const line of lines) {
        ensure(14)
        pdf.text(line, M, y)
        y += 13
      }
      y += 6
    }

    if (s.bullets?.length) {
      pdf.setTextColor(...TEXT)
      pdf.setFont('helvetica', 'normal')
      pdf.setFontSize(9.5)
      for (const b of s.bullets) {
        const clean = b.replace(/`/g, '').replace(/\*\*/g, '')
        const lines = pdf.splitTextToSize(clean, pageW - 2 * M - 14)
        ensure(lines.length * 13 + 3)
        pdf.setFillColor(...ACCENT)
        pdf.circle(M + 3, y - 3, 1.6, 'F')
        for (let i = 0; i < lines.length; i++) {
          pdf.text(lines[i], M + 12, y)
          y += 13
        }
        y += 2
      }
      y += 6
    }

    if (s.table) {
      ensure(60)
      autoTable(pdf, {
        startY: y,
        head: [s.table.head],
        body: s.table.rows,
        margin: { left: M, right: M },
        styles: { fontSize: 8, textColor: TEXT, cellPadding: 4 },
        headStyles: { fillColor: ACCENT, textColor: [255, 255, 255], fontStyle: 'bold', fontSize: 8 },
        alternateRowStyles: { fillColor: [242, 244, 250] },
        theme: 'striped',
      })
      y = (pdf as any).lastAutoTable.finalY + 18
    }

    if (s.code) {
      const lines = s.code.split('\n')
      const blockH = lines.length * 11 + 16
      ensure(Math.min(blockH, pageH - 120))
      pdf.setFillColor(242, 244, 250)
      pdf.roundedRect(M - 6, y - 10, pageW - 2 * M + 12, Math.min(blockH, pageH - y - 60), 6, 6, 'F')
      pdf.setFont('courier', 'normal')
      pdf.setFontSize(8)
      pdf.setTextColor(...TEXT)
      for (const line of lines) {
        ensure(12)
        pdf.text(line.slice(0, 110), M, y)
        y += 11
      }
      y += 16
      pdf.setFont('helvetica', 'normal')
    }
  }

  // ---- footer on every page ----
  const pages = pdf.getNumberOfPages()
  for (let i = 1; i <= pages; i++) {
    pdf.setPage(i)
    pdf.setFontSize(8)
    pdf.setTextColor(...MUTED)
    pdf.text('MRDCP — Market Risk Data Congestion Portal', M, pageH - 28)
    pdf.text(`Page ${i} of ${pages}`, pageW - M, pageH - 28, { align: 'right' })
  }

  pdf.save(filename)
}
