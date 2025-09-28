# fn-matcher

**Intelligent Lost & Found item matching service for rapid reunification**

## Purpose

Multi-factor matching algorithm that intelligently connects lost and found posts through location, visual, text, and temporal analysis to enable rapid item reunification.

**Technology**: Rust + Axum + PostgreSQL/PostGIS + Kafka

## Quick Start

```bash
# 1. Setup environment
cp .env.example .env
# Edit .env with your cloud credentials (see fn-docs/CLOUD-SETUP.md)

# 2. Run migrations
make migrate

# 3. Start service
make dev

# 4. Test
curl http://localhost:3000/health
make e2e-test
```

## Core Features

- **Multi-factor matching**: Location, visual similarity, text analysis, temporal proximity
- **Confidence scoring**: ML-based match quality assessment
- **Claim workflow**: Secure item claiming and verification process
- **Real-time processing**: Event-driven matching as items are posted

## Business Rules

- **Match confidence**: >70% threshold for auto-suggestions, >90% for direct alerts
- **Temporal window**: 7-day matching window (configurable)
- **Geospatial proximity**: Matches within configured radius based on item type
- **Claims management**: 24-hour claim verification window

## Documentation

- **[DEVELOPMENT.md](./DEVELOPMENT.md)** - Complete development guide
- **[../fn-docs/](../fn-docs/)** - Architecture and standards