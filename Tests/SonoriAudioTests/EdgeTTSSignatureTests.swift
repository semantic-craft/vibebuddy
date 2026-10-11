import Foundation
import Testing
@testable import SonoriAudio

@Suite("Edge TTS Signature")
struct EdgeTTSSignatureTests {
    @Test("Generates expected X-MT-Signature header for verified test vector")
    func generatesExpectedHeaderForVerifiedTestVector() throws {
        // 2026-02-22T05:21:00.000Z
        let date = Date(timeIntervalSince1970: 1771737660)
        let traceId = "12345678123412341234123456789abc"
        let secretBase64 = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA="
        let url = "https://dev.microsofttranslator.com/apps/endpoint?api-version=1.0"

        let header = try EdgeTTSSignature.generateHeader(
            endpointURL: url,
            appId: "MSTranslatorAndroidApp",
            secretBase64: secretBase64,
            date: date,
            traceId: traceId
        )

        let expectedHeader = "MSTranslatorAndroidApp::tK6xy90S1EIVhH6VA9RKfNGBJTo0t7FcLYDrbVy6cg4=::sun, 22 feb 2026 05:21:00 GMT::12345678123412341234123456789abc"
        #expect(header == expectedHeader)
    }

    @Test("Throws invalidSecret when given non-base64 secret")
    func throwsOnInvalidSecret() {
        let date = Date(timeIntervalSince1970: 1771737660)
        #expect(throws: EdgeTTSSignatureFailure.invalidSecret) {
            _ = try EdgeTTSSignature.generateHeader(
                secretBase64: "this-is-not-valid-base64!@#",
                date: date,
                traceId: "abc"
            )
        }
    }

    @Test("Throws invalidURL when URL lacks scheme delimiter")
    func throwsOnInvalidURL() {
        let date = Date(timeIntervalSince1970: 1771737660)
        #expect(throws: EdgeTTSSignatureFailure.invalidURL) {
            _ = try EdgeTTSSignature.generateHeader(
                endpointURL: "no-scheme-here",
                date: date,
                traceId: "abc"
            )
        }
    }

    @Test("rfc3986Encode escapes slash, question mark, equals and ampersand")
    func rfc3986EncodeEscapesDelimiters() {
        let raw = "path/to?query=1&b=2"
        let encoded = EdgeTTSSignature.rfc3986Encode(raw)
        #expect(encoded == "path%2Fto%3Fquery%3D1%26b%3D2")
    }
}
