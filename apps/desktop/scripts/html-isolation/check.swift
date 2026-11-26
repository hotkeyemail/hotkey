import AppKit
import WebKit

struct Fixture: Decodable { let key: String; let html: String }
@MainActor final class Check: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
    let fixtures: [Fixture]
    var index = 0
    var probe: Any = NSNull()
    var web: WKWebView!
    init(_ fixtures: [Fixture]) {
        self.fixtures = fixtures
        super.init()
        let config = WKWebViewConfiguration()
        config.userContentController.addUserScript(WKUserScript(source: "window.scriptRan=false;window.links=[];window.keys=[];addEventListener('message',(e)=>{if(e.data&&typeof e.data==='object'&&typeof e.data.hotkeyOpenLink==='string')window.links.push(e.data.hotkeyOpenLink);else if(e.data&&typeof e.data==='object'&&e.data.hotkeyKeyDown)window.keys.push(e.data.hotkeyKeyDown);else if(!(e.data&&typeof e.data==='object'&&typeof e.data.hotkeyEmailHeight==='number'))window.scriptRan=true;else{window.heights=(window.heights||0)+1;window.lastHeight=e.data.hotkeyEmailHeight}})", injectionTime: .atDocumentStart, forMainFrameOnly: true))
        config.userContentController.addUserScript(WKUserScript(source: """
            if (window !== top) {
                const original = window.getComputedStyle;
                window.getComputedStyle = (element, pseudoElement) => {
                    if (element.id === "theme-failure") throw new Error("Synthetic theme failure");
                    return original.call(window, element, pseudoElement);
                };
            }
            """, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        // Inside the mail frame, in a separate world the mail cannot see: read the colors the
        // frame script left, click the fixture link and press a shortcut the way a person would.
        config.userContentController.addUserScript(WKUserScript(source: "if(window!==top&&document.querySelector('#probe')){const q=(s)=>document.querySelector(s),c=(s,p)=>getComputedStyle(q(s))[p],click=new MouseEvent('click',{bubbles:true,cancelable:true});q('#link').dispatchEvent(click);document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'k',code:'KeyK',metaKey:true,bubbles:true}));webkit.messageHandlers.probe.postMessage({background:c('#probe','backgroundColor'),text:c('#probe','color'),border:c('#probe','borderTopColor'),link:c('#link','color'),kept:c('#kept','backgroundColor'),overImage:c('#over-image','color'),whiteOnCanvas:c('#white-on-canvas','color'),whiteOnWhite:c('#white-on-white','color'),blackOnBlack:c('#black-on-black','color'),inheritedOnBlack:c('#inherited-on-black','color'),overColumn:c('#over-column','color'),overOpaqueCell:c('#over-opaque-cell','color'),currentColorBackground:c('#current-color','backgroundColor'),currentColorText:c('#current-color','color'),currentColorChild:c('#current-color-child','color'),overGradient:c('#over-gradient','color'),overContents:c('#over-contents','color'),prevented:click.defaultPrevented,title:q('#link').title})}", injectionTime: .atDocumentEnd, forMainFrameOnly: false, in: .defaultClient))
        config.userContentController.add(self, contentWorld: .defaultClient, name: "probe")
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 900, height: 700), configuration: config)
        web.navigationDelegate = self
    }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        probe = message.body
    }
    func next() {
        if index == fixtures.count { exit(0) }
        probe = NSNull()
        web.appearance = NSAppearance(named: fixtures[index].key.hasPrefix("dark") ? .darkAqua : .aqua)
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
                (()=>{let isolated=false;try{document.querySelector('iframe').contentWindow.document.body}catch(e){isolated=true}return JSON.stringify({isolated,scriptRan:window.scriptRan,heights:window.heights||0,lastHeight:window.lastHeight,links:window.links,keys:window.keys,framePresent:!!document.querySelector('iframe')})})()
            """) { result, error in
                guard error == nil, let value = result as? String,
                      var state = (try? JSONSerialization.jsonObject(with: Data(value.utf8))) as? [String: Any]
                else { print("evaluation-failed"); exit(1) }
                state["probe"] = self.probe
                let line = String(decoding: try! JSONSerialization.data(withJSONObject: state), as: UTF8.self)
                print(self.fixtures[self.index].key + " " + line)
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
