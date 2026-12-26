// pdfpages <file.pdf> <output folder> : page count, size and text layer of each page, and one PNG for each page
import AppKit
import PDFKit
guard CommandLine.arguments.count == 3, let d = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])) else { print("usage: pdfpages <file.pdf> <output folder>"); exit(9) }
print("pages", d.pageCount)
for i in 0..<d.pageCount {
  let p = d.page(at: i)!, b = p.bounds(for: .mediaBox)
  print(i + 1, Int(b.width), "x", Int(b.height), "text characters:", (p.string ?? "").count)
  let im = p.thumbnail(of: CGSize(width: b.width * 1.4, height: b.height * 1.4), for: .mediaBox)
  let png = NSBitmapImageRep(data: im.tiffRepresentation!)!.representation(using: .png, properties: [:])!
  try! png.write(to: URL(fileURLWithPath: CommandLine.arguments[2] + "/p\(i + 1).png"))
}
