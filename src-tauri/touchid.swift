import Foundation
import LocalAuthentication
import Security

let service = "app.termhop.desktop"
let account = "vault-key"

func fail(_ message: String) -> Never {
    fputs(message + "\n", stderr)
    exit(1)
}

guard CommandLine.arguments.count >= 2 else { fail("usage") }

guard let access = SecAccessControlCreateWithFlags(
    nil,
    kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    [.biometryCurrentSet],
    nil
) else {
    fail("unavailable")
}

let base: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: service,
    kSecAttrAccount as String: account,
]

switch CommandLine.arguments[1] {
case "store":
    let data = FileHandle.standardInput.readDataToEndOfFile()
    if data.isEmpty { fail("empty") }
    SecItemDelete(base as CFDictionary)
    var add = base
    add[kSecValueData as String] = data
    add[kSecAttrAccessControl as String] = access
    let status = SecItemAdd(add as CFDictionary, nil)
    if status != errSecSuccess { fail("store \(status)") }
    print("ok")
case "load":
    let context = LAContext()
    var error: NSError?
    guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error) else {
        fail("unavailable")
    }
    let sem = DispatchSemaphore(value: 0)
    var accepted = false
    context.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: "Unlock TermHop") { success, _ in
        accepted = success
        sem.signal()
    }
    sem.wait()
    if !accepted { fail("denied") }
    var query = base
    query[kSecReturnData as String] = true
    query[kSecUseAuthenticationContext as String] = context
    var item: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &item)
    if status != errSecSuccess { fail("load \(status)") }
    guard let data = item as? Data else { fail("load") }
    FileHandle.standardOutput.write(data)
default:
    fail("usage")
}
