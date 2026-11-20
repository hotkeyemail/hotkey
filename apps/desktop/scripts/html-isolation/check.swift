import AppKit
import WebKit

struct Fixture: Decodable { let key: String; let html: String }
@MainActor final class Check: NSObject, WKNavigationDelegate {
    let fixtures: [Fixture]
    var index = 0
    var web: WKWebView!
    init(_ fixtures: [Fixture]) {
        self.fixtures = fixtures
        super.init()
        let config = WKWebViewConfiguration()
        config.userContentController.addUserScript(WKUserScript(source: "window.scriptRan=false;addEventListener('message',(e)=>{if(!(e.data&&typeof e.data==='object'&&typeof e.data.hotkeyEmailHeight==='number'))window.scriptRan=true;else{window.heights=(window.heights||0)+1;window.lastHeight=e.data.hotkeyEmailHeight}})", injectionTime: .atDocumentStart, forMainFrameOnly: true))
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 900, height: 700), configuration: config)
        web.navigationDelegate = self
    }
    func next() {
        if index == fixtures.count { exit(0) }
        web.loadHTMLString(fixtures[index].html, baseURL: URL(string: "https://hotkey.test"))
    }
    func webView(_ webView: WKWebView, didReceive challenge: URLAuthenticationChallenge, completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        // Only this synthetic localhost server's temporary self-signed test certificate.
        if challenge.protectionSpace.host == "localhost", let trust = challenge.protectionSpace.serverTrust {
            completionHandler(.useCredential, URLCredential(trust: trust))
        } else { completionHandler(.performDefaultHandling, nil) }
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) {
            webView.evaluateJavaScript("""
                (()=>{let isolated=false;try{document.querySelector('iframe').contentWindow.document.body}catch(e){isolated=true}return JSON.stringify({isolated,scriptRan:window.scriptRan,heights:window.heights||0,lastHeight:window.lastHeight,framePresent:!!document.querySelector('iframe')})})()
            """) { result, error in
                guard error == nil, let value = result as? String else { print("evaluation-failed"); exit(1) }
                print(self.fixtures[self.index].key + " " + value)
                self.index += 1
                self.next()
            }
        }
    }
}
let fixtures = try JSONDecoder().decode([Fixture].self, from: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
MainActor.assumeIsolated {
    let app = NSApplication.shared
    let check = Check(fixtures)
    check.next()
    DispatchQueue.main.asyncAfter(deadline: .now() + 20) { print("timed-out"); exit(1) }
    app.run()
}
