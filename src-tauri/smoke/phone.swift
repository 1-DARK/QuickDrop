import Cocoa
import WebKit
import CoreImage

let app = NSApplication.shared
let web = WKWebView(frame: NSRect(x:0,y:0,width:375,height:667))
let input = FileHandle.standardInput.readDataToEndOfFile()
let request = String(data:input,encoding:.utf8)!
// large: streamed upload. keep: the same upload with original names.
// named: download where the desktop kept original names.
let mode = ["large:", "named:", "keep:"].first(where: { request.hasPrefix($0) }) ?? ""
let large = mode == "large:" || mode == "keep:"
let keep = mode == "keep:"
let named = mode == "named:"
let raw = String(request.dropFirst(mode.count))
var link = raw
var code = ""
if raw.hasPrefix("http://127.0.0.1:") {
    let pair = raw.components(separatedBy:" ")
    link = pair[0]
    code = pair[1]
} else {
    guard let png = Data(base64Encoded:raw), let image = CIImage(data:png),
          let reader = CIDetector(ofType:CIDetectorTypeQRCode,context:nil,options:[CIDetectorAccuracy:CIDetectorAccuracyHigh]),
          let qr = reader.features(in:image).first as? CIQRCodeFeature, let text = qr.messageString
    else { print("QR decode failed"); exit(1) }
    if text == "Hello 🍃\n<plain text>" {
        print("Offline QR decoded exact Unicode text without a network request")
        exit(0)
    }
    link = text
    print("Decoded desktop QR")
}
guard let url = URL(string:link), url.host == "127.0.0.1", url.scheme == "http", code.allSatisfy({$0.isNumber}) else {exit(1)}
web.load(URLRequest(url:url))
let script = """
(()=>{
 const form=document.querySelector('form')
 if(!form || form.dataset.busy)return false
 if(document.querySelector('#title').textContent === 'Received by computer')return true
 if(!document.querySelector('#upload').hidden) {
   if(!window.sent){
     window.sent=true
     if (\(large)) {
       const files = new DataTransfer(), picker = document.querySelector('#phone-files')
       files.items.add(new File(['....ftypisom', new Uint8Array(3 * 1048576)], \(keep) ? 'Holiday clip.mp4' : 'clip.mp4'))
       picker.files = files.files
       picker.dispatchEvent(new Event('change'))
       if (\(keep)) document.querySelector('#keep-names').click()
     } else {
       const input=document.querySelector('#phone-note')
       input.value='From phone 🍃 <text>'
       input.dispatchEvent(new Event('input'))
     }
     document.querySelector('#send').click()
   }
   return false
 }
 if('\(code)' && !form.hidden){
   document.querySelector('#code').value='\(code)'
   form.requestSubmit()
 }
 function shareOptions(link) {
   const group = link.nextElementSibling
   if (!group?.classList.contains('file-share')) return false
   const buttons = [...group.querySelectorAll('button')]
   if (buttons.map(b => b.textContent).join(',') !== 'WhatsApp,Email,X' || !buttons.every(b => b.querySelector('svg'))) return false
   // Test the actual attachment without sending it to a third-party app.
   let payload
   Object.defineProperty(navigator,'canShare',{configurable:true,value:()=>true})
   Object.defineProperty(navigator,'share',{configurable:true,value:data=>{payload=data}})
   buttons[0].click()
   const file = payload?.files?.[0]
   return file instanceof File && file.name === link.download && file.size > 0 && file.type &&
     payload.files.length === 1 && Object.keys(payload).join(',') === 'files'
 }
 if (!document.querySelector('#files').hidden) {
   const files = [...document.querySelectorAll('#files a')]
   if (!files.every(shareOptions) || document.documentElement.scrollWidth > innerWidth) return false
   if (\(named)) {
     const expected = ['Trip itinerary.pdf', 'trip ITINERARY (2).pdf', 'Sunset.png']
     return files.length === 3 && files.every((a,i) => a.download === expected[i] && a.href.startsWith('blob:')) &&
       files[0].closest('article').textContent.includes('Trip itinerary.pdf')
   }
   if (files.length === 1) return files[0].download === 'QuickDrop-1.zip' && files[0].href.startsWith('blob:')
   const expected = ['png','png','pdf','txt','gif','heic','mp4','mp3','apk','rar']
   return files.length === expected.length && files.every((a,i) => a.download === `QuickDrop-${i+1}.${expected[i]}`) &&
     files[6].closest('article').textContent.includes('3.15 MB') &&
     files.every(a => a.href.startsWith('blob:')) && files.slice(0,2).every(a => a.querySelector('img').naturalWidth === 42)
 }
 if (!document.querySelector('#photo').hidden) {
   const img = document.querySelector('img'), link = document.querySelector('a')
   return img.naturalWidth === 42 && img.naturalHeight === 25 && link.href === img.src && link.download === 'QuickDrop.png' && shareOptions(link)
 }
 const expected = location.pathname.length === 33 ? 'Keep this draft' : 'Hello 🍃\\n<plain text>'
 return document.querySelector('textarea').value === expected &&
 !document.querySelector('section').hidden && !location.hash &&
 [...document.querySelectorAll('#share button')].map(b => b.textContent).join(',') === 'WhatsApp,Email,X' &&
 document.documentElement.scrollWidth <= innerWidth
})()
"""
Timer.scheduledTimer(withTimeInterval:0.2,repeats:true){_ in
 web.evaluateJavaScript(script){result,error in
 if result as? Bool == true {print("Phone content verified");exit(0)}
 }
}
DispatchQueue.main.asyncAfter(deadline:.now()+25){print("Phone test timed out");exit(1)}
app.run()
