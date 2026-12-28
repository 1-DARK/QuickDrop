import Cocoa
import WebKit
import CoreImage

let app = NSApplication.shared
let web = WKWebView(frame: NSRect(x:0,y:0,width:375,height:667))
let input = FileHandle.standardInput.readDataToEndOfFile()
let raw = String(data:input,encoding:.utf8)!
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
     const input=document.querySelector('#phone-note')
     input.value='From phone 🍃 <text>'
     input.dispatchEvent(new Event('input'))
     document.querySelector('#send').click()
   }
   return false
 }
 if('\(code)' && !form.hidden){
   document.querySelector('#code').value='\(code)'
   form.requestSubmit()
 }
 if (!document.querySelector('#files').hidden) {
   const files = [...document.querySelectorAll('#files a')]
   return files.map(a => a.download).join(',') === 'QuickDrop-1.png,QuickDrop-2.png,QuickDrop-3.pdf,QuickDrop-4.txt' &&
     files.every(a => a.href.startsWith('blob:')) && files.slice(0,2).every(a => a.querySelector('img').naturalWidth === 42)
 }
 if (!document.querySelector('#photo').hidden) {
   const img = document.querySelector('img'), link = document.querySelector('a')
   return img.naturalWidth === 42 && img.naturalHeight === 25 && link.href === img.src && link.download === 'QuickDrop.png'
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
DispatchQueue.main.asyncAfter(deadline:.now()+10){print("Phone test timed out");exit(1)}
app.run()
