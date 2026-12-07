#import <Vision/Vision.h>
#include <stdlib.h>
unsigned char *person_mask(const unsigned char *jpeg, size_t length, unsigned *w, unsigned *h) {
    @autoreleasepool {
        static VNGeneratePersonSegmentationRequest *request;
        if (!request) {
            request = [VNGeneratePersonSegmentationRequest new];
            request.qualityLevel = VNGeneratePersonSegmentationRequestQualityLevelAccurate;
            request.outputPixelFormat = kCVPixelFormatType_OneComponent8;
        }
        NSData *bytes = [NSData dataWithBytesNoCopy:(void *)jpeg length:length freeWhenDone:NO];
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithData:bytes options:@{}];
        if (![handler performRequests:@[request] error:nil]) return NULL;
        CVPixelBufferRef mask = request.results.firstObject.pixelBuffer;
        if (!mask || CVPixelBufferLockBaseAddress(mask,kCVPixelBufferLock_ReadOnly)) return NULL;
        *w=CVPixelBufferGetWidth(mask); *h=CVPixelBufferGetHeight(mask);
        unsigned char *out=malloc((size_t)*w * *h);
        const unsigned char *src=CVPixelBufferGetBaseAddress(mask);
        if(out) for(unsigned y=0;y<*h;y++) memcpy(out+(size_t)y * *w,src+y*CVPixelBufferGetBytesPerRow(mask),*w);
        CVPixelBufferUnlockBaseAddress(mask,kCVPixelBufferLock_ReadOnly);
        return out;
    }
}
