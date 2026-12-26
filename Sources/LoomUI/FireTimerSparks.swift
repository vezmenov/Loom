import Foundation
import LoomCoreAnimation
import LoomGeometry
import LoomCore

final class FireTimerSparks {
    struct Particle {
        fileprivate let spark: LoomFireTimerSpark
        var position: CGPoint { CGPoint(x: spark.position.x, y: spark.position.y) }
        var velocity: CGVector { CGVector(dx: spark.velocity.x, dy: spark.velocity.y) }
        var birth: CFTimeInterval { spark.birth }
        var lifetime: CFTimeInterval { spark.lifetime }

        func opacity(at time: CFTimeInterval) -> CGFloat { spark.opacity(at: time) }
    }

    private var simulation = LoomFireTimerSparksSimulation()
    var particles: [Particle] { simulation.particles.map { Particle(spark: $0) } }
    private var atStartupClamp = false

    func advance(time: CFTimeInterval, head: CGPoint, angle: CGFloat, random: (UInt32) -> UInt32 = arc4random_uniform, speedRandom: () -> UInt32 = arc4random) {
        simulation.advance(time: time, head: LoomPoint(x: head.x, y: head.y), angle: Double(angle), random: random, speedRandom: speedRandom)
    }

    func draw(time: CFTimeInterval, head: CGPoint, angle: CGFloat, lineWidth: CGFloat, color: CGColor, size: CGSize, scale: CGFloat, space: CGColorSpace, atStartupClamp: Bool, isBlank: Bool) -> CGContext? {
        guard LoomFireTimerSparksPlan.shouldDraw(atStartupClamp: atStartupClamp, wasAtStartupClamp: self.atStartupClamp, isBlank: isBlank) else { return nil }
        self.atStartupClamp = atStartupClamp
        advance(time: time, head: head, angle: angle)
        guard let (width, height) = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale),
              let context = LoomRasterSpace.context(width: width, height: height, space: space) else { return nil }

        context.scaleBy(x: scale, y: -scale)
        context.translateBy(x: 0, y: -size.height)
        context.setFillColor(color)
        let diameter = FireTimerEmitter.diameter(lineWidth: lineWidth)
        let radius = diameter / 2
        for particle in particles {
            context.setAlpha(particle.opacity(at: time))
            context.fillEllipse(in: CGRect(x: particle.position.x - radius, y: particle.position.y - radius, width: diameter, height: diameter))
        }
        return context
    }
}
